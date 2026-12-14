use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;

#[test]
fn vault_entry_validates_redacts_and_summarizes() {
    let mut rng = StdRng::seed_from_u64(42);
    let id = VaultEntryId::generate(&mut rng);
    assert_eq!(id.as_str().len(), VAULT_ENTRY_ID_LEN);

    let entry = VaultEntry::from_input(
        id.clone(),
        VaultEntryInput {
            label: "  GitHub  ".into(),
            username: "  alice@example.com ".into(),
            url: Some(" https://github.com ".into()),
            secret: VaultSecret::new("s3cr3t-pass".into()),
            totp_secret: Some(VaultSecret::new("JBSWY3DPEHPK3PXP".into())),
            notes: Some(VaultSecret::new("recovery-1\nrecovery-2".into())),
        },
        1_750_000_000,
    )
    .unwrap();

    assert_eq!(entry.label, "GitHub");
    assert_eq!(entry.username, "alice@example.com");
    assert_eq!(entry.url.as_deref(), Some("https://github.com"));
    let dbg = format!("{entry:?}");
    assert!(!dbg.contains("s3cr3t-pass") && !dbg.contains("JBSWY3DPEHPK3PXP") && !dbg.contains("recovery-1"));

    let json = serde_json::to_string(&entry).unwrap();
    let roundtrip: VaultEntry = serde_json::from_str(&json).unwrap();
    assert_eq!(roundtrip, entry);

    let summary = entry.summary();
    assert_eq!(summary.id, id);
    assert!(summary.has_secret && summary.has_totp && summary.has_notes);
}

#[test]
fn vault_entry_rejects_bad_label_control_chars_and_bad_totp() {
    let id = VaultEntryId::try_from("0123456789abcdef").unwrap();
    let make = |input: VaultEntryInput| VaultEntry::from_input(id.clone(), input, 0);

    assert_eq!(
        make(VaultEntryInput::default()),
        Err(ProfileVaultError::EmptyLabel)
    );
    assert_eq!(
        make(VaultEntryInput {
            label: "Bad\nLabel".into(),
            ..VaultEntryInput::default()
        }),
        Err(ProfileVaultError::ControlChars("label"))
    );
    assert_eq!(
        make(VaultEntryInput {
            label: "Site".into(),
            totp_secret: Some(VaultSecret::new("not-valid-base32!".into())),
            ..VaultEntryInput::default()
        }),
        Err(ProfileVaultError::InvalidTotp)
    );
}
