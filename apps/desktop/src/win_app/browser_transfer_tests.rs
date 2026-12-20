use super::*;

#[test]
fn manifest_schemas_and_extension_id_validators_match_spec() {
    assert!(
        validate_chrome_id(DEFAULT_CHROME_ID).is_ok()
            && validate_chrome_id("zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz").is_err()
    );
    assert!(
        validate_firefox_id("{12345678-1234-4123-8123-123456789abc}").is_ok()
            && validate_firefox_id("transfer@anclav.dev").is_ok()
            && validate_firefox_id("bad id").is_err()
    );
    let w = r"C:\Users\dev\AppData\Local\anclav\native-host\anclav-native-host.exe";
    let cm = build_manifest_json(BrowserKind::Chrome, w, &[DEFAULT_CHROME_ID.to_owned()]);
    assert_eq!(
        (&cm["name"], &cm["type"], &cm["path"]),
        (&json!(HOST_NAME), &json!("stdio"), &json!(w))
    );
    assert_eq!(
        cm["allowed_origins"],
        json!([format!("chrome-extension://{DEFAULT_CHROME_ID}/")])
    );
    let fid = "{12345678-1234-4123-8123-123456789abc}".to_owned();
    assert_eq!(
        build_manifest_json(BrowserKind::Firefox, w, std::slice::from_ref(&fid))
            ["allowed_extensions"],
        json!([fid])
    );
}

#[test]
fn browser_detection_finds_installed_windows_browsers_in_fixed_roots() {
    let dir = tempfile::tempdir().expect("tempdir");
    let roots = WinBrowserRoots {
        dirs: vec![dir.path().join("pf"), dir.path().join("local")],
    };
    for rel in [
        r"Google\Chrome\Application\chrome.exe",
        r"Mozilla Firefox\firefox.exe",
    ] {
        let p = dir
            .path()
            .join("pf")
            .join(rel.replace('\\', std::path::MAIN_SEPARATOR_STR));
        fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        fs::write(p, b"").expect("write");
    }
    assert!(
        roots.find_browser(&BROWSERS[0]).is_some()
            && roots.find_browser(&BROWSERS[1]).is_none()
            && roots.find_browser(&BROWSERS[5]).is_some()
    );
    let big = dir.path().join("oversized.json");
    fs::write(&big, vec![b' '; MAX_MANIFEST_BYTES + 1]).expect("write oversized");
    assert!(!inspect_manifest(BrowserKind::Chrome, &big, "").0);
}

#[test]
fn install_and_uninstall_materialize_exe_handle_unicode_metachars_and_clean_legacy_cmd() {
    let dir = tempfile::tempdir().expect("tempdir");
    // Exercise Cyrillic + CJK + former cmd.exe metacharacters (`&`, `%`, `!`, `^`).
    let tricky = dir.path().join("Иван_山田&a%PATH%!^");
    let cli_dir = tricky.join("bin");
    let base = tricky.join("anclav");
    let nh_dir = base.join(NH_DIR);
    fs::create_dir_all(&cli_dir).expect("mkdir cli");
    fs::create_dir_all(&nh_dir).expect("mkdir nh");

    let anclav_exe = cli_dir.join("anclav.exe");
    // > 64 KiB so multi-chunk comparison in `files_match` is covered.
    let payload_v1: Vec<u8> = (0..70_000usize)
        .map(|i| u8::try_from((i * 31 + 7) & 0xFF).unwrap_or(0))
        .collect();
    fs::write(&anclav_exe, &payload_v1).expect("write fake anclav.exe");

    let legacy_cmd = nh_dir.join(LEGACY_WRAPPER_CMD);
    fs::write(&legacy_cmd, b"@echo off\r\n").expect("seed legacy cmd");

    let (c_str, f_str, fid) =
        write_native_host_files(&base, &anclav_exe, None, None).expect("install files");

    let wrapper_exe = nh_dir.join(WRAPPER_EXE);
    assert!(wrapper_exe.is_file(), "anclav-native-host.exe must exist");
    assert_eq!(
        fs::read(&wrapper_exe).expect("read wrapper"),
        payload_v1,
        "wrapper bytes must match anclav.exe"
    );
    assert!(
        !legacy_cmd.exists(),
        "legacy anclav-native-host.cmd must be cleaned up on install"
    );

    let expected_wrapper = strip_extended(&wrapper_exe).expect("strip wrapper");
    let (c_ok, c_valid, c_ids) =
        inspect_manifest(BrowserKind::Chrome, Path::new(&c_str), &expected_wrapper);
    assert!(c_ok && c_valid && c_ids == vec![DEFAULT_CHROME_ID.to_owned()]);
    let (f_ok, f_valid, f_ids) =
        inspect_manifest(BrowserKind::Firefox, Path::new(&f_str), &expected_wrapper);
    assert!(f_ok && f_valid && f_ids == vec![fid]);

    // Idempotent fast-path when bytes match: keep existing wrapper untouched.
    assert_eq!(
        materialize_wrapper_exe(&anclav_exe, &nh_dir).expect("idempotent materialize"),
        wrapper_exe
    );

    // Updating anclav.exe replaces wrapper_exe with the new bytes.
    let payload_v2 = b"MZ-updated-anclav-cli-shim-v2".to_vec();
    fs::write(&anclav_exe, &payload_v2).expect("update anclav.exe");
    materialize_wrapper_exe(&anclav_exe, &nh_dir).expect("update materialize");
    assert_eq!(fs::read(&wrapper_exe).expect("read updated"), payload_v2);

    // Uninstall removes wrapper_exe, legacy .cmd, and both manifests.
    fs::write(&legacy_cmd, b"@echo off\r\n").expect("re-seed legacy cmd");
    remove_native_host_files(&base).expect("uninstall files");
    for gone in [
        wrapper_exe,
        legacy_cmd,
        PathBuf::from(c_str),
        PathBuf::from(f_str),
    ] {
        assert!(!gone.exists(), "expected {gone:?} to be removed");
    }
}

#[test]
fn materialize_wrapper_exe_rejects_non_file_source_and_target_dir() {
    let dir = tempfile::tempdir().expect("tempdir");
    let src_dir = dir.path().join("not-a-file");
    let nh_dir = dir.path().join(NH_DIR);
    fs::create_dir_all(&src_dir).expect("mkdir src");
    assert!(materialize_wrapper_exe(&src_dir, &nh_dir).is_err());

    let src_file = dir.path().join("anclav.exe");
    fs::write(&src_file, b"MZ-test").expect("write src");
    fs::create_dir_all(nh_dir.join(WRAPPER_EXE)).expect("mkdir dir at target");
    assert!(materialize_wrapper_exe(&src_file, &nh_dir).is_err());
}
