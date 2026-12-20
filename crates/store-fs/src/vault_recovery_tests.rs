use std::sync::Arc;

use anclav_app::{ProxyVault, SecretVault, ServerVault};
use anclav_domain::{
    Exit, PrivateKey, ProfileSecrets, ProxyId, ProxySecrets, ServerId, ServerSecrets, VaultId,
};
use rand::RngCore;

use super::*;
use crate::local_vault::tests::{MockKeys, NoLegacy};
use crate::vault_crypto::MasterKeyProvider;

fn sample_profile_secrets(pw: &str) -> ProfileSecrets {
    let exit = format!("socks5://alice:{pw}@127.0.0.1:1080")
        .parse::<Exit>()
        .unwrap()
        .split()
        .1;
    ProfileSecrets {
        exit,
        ..ProfileSecrets::default()
    }
}

#[test]
fn recovery_key_roundtrip_and_format() {
    let mut random_key = [0u8; MASTER_KEY_LEN];
    rand::rng().fill_bytes(&mut random_key);
    for raw in [[0u8; MASTER_KEY_LEN], [0xffu8; MASTER_KEY_LEN], random_key] {
        let encoded = encode_recovery_key_bytes(&raw);
        assert_eq!(encoded.len(), FORMATTED_LEN);
        assert!(encoded.starts_with("ANCL-"));
        let groups: Vec<&str> = encoded.split('-').collect();
        assert_eq!(groups.len(), 1 + GROUP_COUNT);
        assert_eq!(groups[0], "ANCL");
        for g in &groups[1..] {
            assert_eq!(g.len(), GROUP_LEN);
            assert!(g.bytes().all(|b| CROCKFORD_ALPHABET.contains(&b)));
        }
        let decoded = decode_recovery_key(&encoded).unwrap();
        assert_eq!(*decoded, raw);
    }
}

#[test]
fn recovery_key_rejects_every_single_char_typo() {
    let mut key = [0u8; MASTER_KEY_LEN];
    for (i, b) in key.iter_mut().enumerate() {
        *b = u8::try_from(i).unwrap().wrapping_mul(37).wrapping_add(11);
    }
    let encoded = encode_recovery_key_bytes(&key);
    let bytes = encoded.as_bytes();
    // Mutate each of the 55 Crockford payload characters to a distinct valid symbol.
    for (pos, &orig) in bytes.iter().enumerate().skip(RECOVERY_PREFIX.len() + 1) {
        if orig == b'-' {
            continue;
        }
        let replacement = if orig == b'0' { b'1' } else { b'0' };
        let mut mutated = bytes.to_vec();
        mutated[pos] = replacement;
        let mutated_str = String::from_utf8(mutated).unwrap();
        let err = decode_recovery_key(&mutated_str).unwrap_err();
        assert!(
            matches!(
                err,
                RecoveryKeyError::InvalidChecksum | RecoveryKeyError::InvalidFormat
            ),
            "position {pos} typo was unexpectedly accepted"
        );
    }
}

#[test]
fn recovery_key_tolerates_case_whitespace_hyphens_and_crockford_aliases() {
    let mut key = [0u8; MASTER_KEY_LEN];
    for (i, b) in key.iter_mut().enumerate() {
        *b = u8::try_from(i).unwrap().wrapping_mul(13).wrapping_add(5);
    }
    let encoded = encode_recovery_key_bytes(&key);

    // Lowercase + whitespace + newlines + no hyphens.
    let no_hyphens = encoded.replace('-', "");
    let messy = format!("  \n\t {} \r\n ", no_hyphens.to_ascii_lowercase());
    assert_eq!(*decode_recovery_key(&messy).unwrap(), key);

    // Crockford ambiguous characters: O -> 0, I/L -> 1 (only in payload after ANCL).
    let rest = &encoded[RECOVERY_PREFIX.len()..];
    let aliased = format!("ancl{}", rest.replace('0', "o").replace('1', "l"));
    assert_eq!(*decode_recovery_key(&aliased).unwrap(), key);

    // Invalid inputs rejected cleanly.
    assert_eq!(decode_recovery_key(""), Err(RecoveryKeyError::InvalidFormat));
    assert_eq!(
        decode_recovery_key(&encoded.replace("ANCL", "XXXX")),
        Err(RecoveryKeyError::InvalidFormat)
    );
    assert_eq!(
        decode_recovery_key(&format!("{}A", encoded.as_str())),
        Err(RecoveryKeyError::InvalidFormat)
    );
    assert_eq!(
        decode_recovery_key(&encoded[..encoded.len() - 1]),
        Err(RecoveryKeyError::InvalidFormat)
    );
    // 'U' is not in Crockford Base32 alphabet.
    let mut with_u = encoded.as_bytes().to_vec();
    with_u[5] = b'U';
    assert_eq!(
        decode_recovery_key(std::str::from_utf8(&with_u).unwrap()),
        Err(RecoveryKeyError::InvalidFormat)
    );
}

#[test]
fn recovery_key_rejects_nonzero_trailing_padding_bits() {
    let mut key = [0u8; MASTER_KEY_LEN];
    for (i, b) in key.iter_mut().enumerate() {
        *b = u8::try_from(i).unwrap().wrapping_mul(19).wrapping_add(3);
    }
    let encoded = encode_recovery_key_bytes(&key);
    let last_byte = encoded.as_bytes()[FORMATTED_LEN - 1];
    let base_val = decode_crockford_symbol(last_byte).unwrap();
    assert_eq!(
        base_val & 0b111,
        0,
        "valid key must have zero trailing padding bits"
    );

    for pad in 1u8..=0b111 {
        let mut mutated = encoded.as_bytes().to_vec();
        mutated[FORMATTED_LEN - 1] = CROCKFORD_ALPHABET[usize::from(base_val | pad)];
        let mutated_str = std::str::from_utf8(&mutated).unwrap();
        assert_eq!(
            decode_recovery_key(mutated_str),
            Err(RecoveryKeyError::InvalidFormat),
            "trailing padding bits {pad:#05b} must be rejected"
        );
    }
}

#[test]
fn restore_rejects_wrong_key_without_clobbering_keychain_and_unlocks_with_correct_key() {
    let dir = tempfile::tempdir().unwrap();
    let scope = "a1b2c3d4e5f60708";
    let account = master_account(scope);
    let keys = Arc::new(MockKeys::default());
    let vault = LocalVault::with_backends(
        dir.path().to_path_buf(),
        scope.to_owned(),
        false,
        Arc::clone(&keys) as Arc<dyn MasterKeyProvider>,
        Arc::new(NoLegacy),
    );

    // Populate real vault.enc with profile, server, and proxy secrets.
    let vid = VaultId::try_from("0123456789abcdef0123456789abcdef".to_owned()).unwrap();
    let sid = ServerId::try_from("0123456789abcdef").unwrap();
    let pid = ProxyId::generate(&mut rand::rng());
    let prof = sample_profile_secrets("top-secret-pw");
    let srv = ServerSecrets {
        key: Some(PrivateKey("ssh-key-body".to_owned())),
        ..ServerSecrets::default()
    };
    let prx = ProxySecrets {
        password: Some("proxy-pass".into()),
    };
    SecretVault::set(&vault, &vid, &prof).unwrap();
    ServerVault::set(&vault, &sid, &srv).unwrap();
    ProxyVault::set(&vault, &pid, &prx).unwrap();

    let exported = vault.export_recovery_key().unwrap();
    assert!(dir.path().join(crate::local_vault::VAULT_FILE).is_file());

    // Simulate moving to a new computer / resetting Keychain: delete master key & clear cache.
    keys.delete(&account).unwrap();
    vault.clear_cache();
    assert!(!keys.has(&account));
    assert!(SecretVault::get(&vault, &vid).is_err());

    // Wrong recovery key (valid format + valid checksum) MUST be rejected and NOT written to Keychain.
    let wrong_raw = [0x42u8; MASTER_KEY_LEN];
    let wrong_key_str = encode_recovery_key_bytes(&wrong_raw);
    let err = vault.restore_from_recovery_key(&wrong_key_str).unwrap_err();
    assert_eq!(
        err.downcast_ref::<RecoveryKeyError>(),
        Some(&RecoveryKeyError::VaultMismatch)
    );
    assert!(!keys.has(&account), "wrong key must never be written to Keychain");

    // Put a different placeholder key in Keychain to verify a failed restore does NOT overwrite it.
    let sentinel = Zeroizing::new([0x99u8; MASTER_KEY_LEN]);
    keys.store(&account, &sentinel).unwrap();
    let err2 = vault.restore_from_recovery_key(&wrong_key_str).unwrap_err();
    assert_eq!(
        err2.downcast_ref::<RecoveryKeyError>(),
        Some(&RecoveryKeyError::VaultMismatch)
    );
    assert_eq!(keys.load(&account).unwrap(), Some(sentinel));

    // Correct recovery key verifies against vault.enc, writes to Keychain, clears cache, and unlocks cleanly.
    vault.restore_from_recovery_key(&exported).unwrap();
    assert!(keys.has(&account));
    assert_eq!(SecretVault::get(&vault, &vid).unwrap(), prof);
    assert_eq!(ServerVault::get(&vault, &sid).unwrap(), srv);
    assert_eq!(ProxyVault::get(&vault, &pid).unwrap(), prx);
}

#[test]
fn restore_succeeds_when_vault_file_does_not_exist_yet() {
    let dir = tempfile::tempdir().unwrap();
    let scope = "0011223344556677";
    let account = master_account(scope);
    let keys = Arc::new(MockKeys::default());
    let vault = LocalVault::with_backends(
        dir.path().to_path_buf(),
        scope.to_owned(),
        false,
        Arc::clone(&keys) as Arc<dyn MasterKeyProvider>,
        Arc::new(NoLegacy),
    );

    let raw = [0x5au8; MASTER_KEY_LEN];
    let encoded = encode_recovery_key_bytes(&raw);
    vault.restore_from_recovery_key(&encoded).unwrap();
    assert_eq!(keys.load(&account).unwrap(), Some(Zeroizing::new(raw)));
}

#[test]
fn restore_with_leaves_vault_key_untouched_when_external_persist_fails() {
    let dir = tempfile::tempdir().unwrap();
    let layout = crate::Layout::new(dir.path());
    let initial_key = [0x11u8; MASTER_KEY_LEN];
    let vault = Vault::with_ram_key_for_tests(&layout, crate::ProgramDirs::only(vec![]), initial_key);

    let vid = VaultId::try_from("abcdef0123456789abcdef0123456789".to_owned()).unwrap();
    let prof = sample_profile_secrets("atomic-persist-secret");
    SecretVault::set(&vault, &vid, &prof).unwrap();
    let exported = vault.export_recovery_key().unwrap();

    // Replace RAM key with a different placeholder so we can observe whether restore commits.
    let stale_key = [0x22u8; MASTER_KEY_LEN];
    vault.set_ram_master_key(stale_key);
    assert!(SecretVault::get(&vault, &vid).is_err());

    // Failing external persist (e.g. DPAPI SaveVaultMasterKey error) MUST NOT mutate RAM key.
    let mut persisted = None;
    let err = vault
        .restore_from_recovery_key_with(&exported, |raw| {
            persisted = Some(*raw);
            Err("simulated DPAPI write error".to_owned())
        })
        .unwrap_err();
    assert!(err.to_string().contains("simulated DPAPI write error"), "{err}");
    assert_eq!(persisted, Some(initial_key));
    assert!(
        SecretVault::get(&vault, &vid).is_err(),
        "RAM key must stay untouched after failed persist_external"
    );

    // Succeeding external persist commits atomically and unlocks vault.enc.
    let restored = vault
        .restore_from_recovery_key_with(&exported, |raw| {
            assert_eq!(raw, &initial_key);
            Ok(())
        })
        .unwrap();
    assert_eq!(*restored, initial_key);
    assert_eq!(SecretVault::get(&vault, &vid).unwrap(), prof);
}
