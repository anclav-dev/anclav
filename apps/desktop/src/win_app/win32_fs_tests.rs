use super::*;

#[test]
fn reparse_tag_allowlist_permits_cloud_and_rejects_links_and_junctions() {
    for nibble in 0u32..=0xF {
        assert!(is_allowed_reparse_tag(IO_REPARSE_TAG_CLOUD | (nibble << 12)));
    }
    assert!(is_allowed_reparse_tag(IO_REPARSE_TAG_ONEDRIVE));
    for blocked in [
        IO_REPARSE_TAG_SYMLINK,
        IO_REPARSE_TAG_MOUNT_POINT,
        0x9000_001C,
        0x8000_001B,
        0,
    ] {
        assert!(!is_allowed_reparse_tag(blocked), "blocked 0x{blocked:08X}");
    }
}

#[test]
fn validate_win_path_lexical_and_reparse_reject_unc_device_ads_and_trailing_dot_or_space() {
    for root in [r"C:\", "C:/", r"\\?\C:\"] {
        assert!(validate_win_path_lexical(Path::new(root)).is_ok(), "root {root:?}");
        assert!(check_reparse_point_safe(Path::new(root)).is_ok(), "root {root:?}");
    }
    for ok in [
        r"C:\Users\dev\.ssh\config",
        r"C:\Users\dev\.wslconfig",
        r"\\?\C:\Users\dev\.ssh\config",
    ] {
        assert!(validate_win_path_lexical(Path::new(ok)).is_ok(), "must allow {ok:?}");
    }
    for bad in [
        "C:",
        r"\\?\C:",
        r"C:relative",
        r"relative\path",
        "relative/path",
        r"\root\relative",
        "/root/relative",
        r"C:\dir\junction\.",
        "C:\\dir\\junction\\.\\",
        r"C:\dir\junction/.",
        r"C:\dir\junction\..",
        r"C:\dir\junction\. ",
        r"C:\dir\junction\.. ",
        r"C:\dir\junction.",
        r"C:\dir\junction ",
        r"C:\dir\junction.\sub",
        r"C:\dir\junction \sub",
        r"C:\dir\.\sub",
        r"C:\dir\..\sub",
        ".",
        "..",
        "...",
        r"C:\dir\junction:",
        r"\\?\C:\dir\junction:",
        r"C:\dir\junction:\",
        r"C:\dir\file.txt:ads",
        r"C:\dir\file.txt:$DATA",
        ":stream",
        "",
        r"\",
        "///",
        r"\\.\pipe\foo",
        "//./pipe/foo",
        r"\\.\GLOBALROOT\test",
        r"\\?\GLOBALROOT\Device",
        r"\\?\UNC\attacker.example\share\file",
        r"\\attacker.example\share\file",
        "//attacker.example/share/file",
        r"\/attacker/share",
        r"/\attacker/share",
    ] {
        assert!(validate_win_path_lexical(Path::new(bad)).is_err(), "lexical must reject {bad:?}");
        assert!(check_reparse_point_safe(Path::new(bad)).is_err(), "reparse must reject {bad:?}");
    }
}

#[test]
fn owner_only_dacl_applies_to_temp_file_and_remains_readable_by_current_user() {
    const TEST_KEY: &str = "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXk\n-----END OPENSSH PRIVATE KEY-----\n";
    let dir = tempfile::tempdir().expect("tempdir");
    let key_file = dir.path().join("test-key.pem");
    fs::write(&key_file, TEST_KEY.as_bytes()).expect("write");
    set_owner_only_file_dacl(&key_file).expect("apply owner-only DACL");
    assert_eq!(fs::read_to_string(&key_file).expect("read"), TEST_KEY);
}

#[test]
fn hkcu_default_sz_roundtrip_validation_and_delete() {
    struct Cleanup(String);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = reg_delete_hkcu_key(&self.0);
        }
    }
    let subkey = format!(
        r"Software\anclav-test-{}-{:016x}",
        std::process::id(),
        rand::random::<u64>()
    );
    let _cleanup = Cleanup(subkey.clone());
    assert_eq!(reg_query_hkcu_default_sz(&subkey), None);
    reg_set_hkcu_default_sz(&subkey, "anclav-value").expect("set default REG_SZ");
    assert_eq!(reg_query_hkcu_default_sz(&subkey).as_deref(), Some("anclav-value"));
    assert!(reg_set_hkcu_default_sz("Software\\bad\0key", "x").is_err());
    assert!(reg_set_hkcu_default_sz(&subkey, "bad\0val").is_err());
    assert!(reg_delete_hkcu_key("Software\\bad\0key").is_err());
    reg_delete_hkcu_key(&subkey).expect("delete temp key");
    assert_eq!(reg_query_hkcu_default_sz(&subkey), None);
    reg_delete_hkcu_key(&subkey).expect("missing key delete must succeed");
}
