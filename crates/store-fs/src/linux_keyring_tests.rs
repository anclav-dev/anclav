use super::*;
use crate::vault_crypto::generate_master_key;

#[test]
fn keyfile_roundtrips_and_enforces_private_mode() {
    let dir = tempfile::tempdir().unwrap();
    let key_dir = dir.path().join("keys");
    let store = LinuxMasterKey::file_only(key_dir.clone());
    let acct = "0123456789abcdef.master";
    assert!(store.load(acct).unwrap().is_none());

    let key = generate_master_key();
    store.store(acct, &key).unwrap();
    let loaded = store.load(acct).unwrap().unwrap();
    assert_eq!(*loaded, *key);

    let path = key_file_path(&key_dir, VAULT_KEY_SERVICE, acct).unwrap();
    let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, KEY_FILE_MODE);

    store.delete(acct).unwrap();
    assert!(store.load(acct).unwrap().is_none());
}

#[test]
fn rejects_invalid_account_names_and_relative_key_dirs() {
    let dir = tempfile::tempdir().unwrap();
    let store = LinuxMasterKey::file_only(dir.path().to_path_buf());
    for bad in ["", "../escape", "a/b", "a\0b", "has space"] {
        assert!(store.load(bad).is_err(), "{bad:?}");
    }

    let relative = LinuxMasterKey::file_only(PathBuf::from(".config/anclav/keys"));
    let key = generate_master_key();
    assert!(relative.load("0123456789abcdef.master").is_err());
    assert!(relative.store("0123456789abcdef.master", &key).is_err());
}

#[test]
fn resolve_key_dir_prefers_absolute_xdg_home_passwd_and_rejects_relative() {
    assert_eq!(
        resolve_key_dir(
            Some(PathBuf::from("/xdg")),
            Some(PathBuf::from("/home/alice")),
            Some(PathBuf::from("/home/pw")),
        ),
        Some(PathBuf::from("/xdg/anclav/keys"))
    );
    assert_eq!(
        resolve_key_dir(
            Some(PathBuf::from("relative/xdg")),
            Some(PathBuf::from("/home/alice")),
            Some(PathBuf::from("/home/pw")),
        ),
        Some(PathBuf::from("/home/alice/.config/anclav/keys"))
    );
    assert_eq!(
        resolve_key_dir(
            None,
            Some(PathBuf::from("relative/home")),
            Some(PathBuf::from("/home/pw")),
        ),
        Some(PathBuf::from("/home/pw/.config/anclav/keys"))
    );
    assert_eq!(
        resolve_key_dir(None, Some(PathBuf::new()), Some(PathBuf::from("rel"))),
        None
    );
}

#[test]
fn a_session_without_the_keyring_refuses_a_key_the_keyring_was_noted_holding() {
    let err = unreachable_with_mark(false, true).unwrap_err();
    assert!(err.to_string().contains("key-storage keyfile"), "{err}");
    unreachable_with_mark(false, false).unwrap();
    unreachable_with_mark(true, true).unwrap();
    // The mark lives beside the key files, never as a key of the vault's service.
    let dir = tempfile::tempdir().unwrap();
    let only = SecretServiceOnly {
        key_dir: Some(dir.path().to_owned()),
    };
    let (_, mark) = only.mark("0123456789abcdef.master").unwrap();
    assert!(mark.starts_with(dir.path()));
    assert_ne!(
        mark,
        key_file_path(dir.path(), VAULT_KEY_SERVICE, "0123456789abcdef.master").unwrap()
    );
}
