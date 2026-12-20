use super::*;

fn test_roots() -> SystemRoots {
    SystemRoots {
        system_root: r"C:\Windows".to_owned(),
        program_files: vec![r"C:\Program Files".to_owned(), r"C:\Program Files (x86)".to_owned()],
        user_profile: Some(r"C:\Users\dev".to_owned()),
        user_data_dir: Some(r"C:\Users\dev\AppData\Local\anclav".to_owned()),
    }
}

#[test]
fn rejects_roots_system_program_files_userprofile_unc_ads_and_dos_devices() {
    let roots = test_roots();
    let no_dir = |_: &Path| Ok(DirState::Missing);
    for (input, expected_code) in [
        ("", "empty_path"),
        ("   ", "empty_path"),
        (r"C:\", "system_path"),
        (r"D:/", "system_path"),
        (r"C:\Windows", "system_path"),
        (r"C:\Windows\System32\anclav", "system_path"),
        (r"C:\Program Files\anclav", "system_path"),
        (r"C:\Program Files (x86)\anclav", "system_path"),
        (r"C:\Users\dev", "system_path"),
        (r"\\server\share\anclav", "invalid_path"),
        (r"\\.\pipe\anclav", "invalid_path"),
        (r"C:\Apps\anclav:ads", "invalid_path"),
        (r"C:\Apps\CON", "invalid_path"),
        (r"C:\Apps\NUL.txt", "invalid_path"),
        (r"relative\anclav", "invalid_path"),
    ] {
        let err = normalize_with_probe(input, None, &roots, no_dir, false).err().map(|e| e.0);
        assert_eq!(err, Some(expected_code), "input={input:?}");
    }
    assert!(normalize_with_probe(r"C:\Users\dev\anclav", None, &roots, no_dir, false).is_ok());
}

#[test]
fn rejects_user_data_dir_collision_except_legacy_in_place() {
    let roots = test_roots();
    let no_dir = |_: &Path| Ok(DirState::Missing);

    // Fresh install must not target %LOCALAPPDATA%\anclav or any child under it.
    assert_eq!(
        normalize_with_probe(r"C:\Users\dev\AppData\Local\anclav", None, &roots, no_dir, false)
            .err()
            .map(|e| e.0),
        Some("system_path")
    );
    assert_eq!(
        normalize_with_probe(r"C:\Users\dev\AppData\Local\anclav\bin", None, &roots, no_dir, false)
            .err()
            .map(|e| e.0),
        Some("system_path")
    );
    // Auto-appending `\anclav` onto non-empty %LOCALAPPDATA% must also be blocked.
    assert_eq!(
        normalize_with_probe(
            r"C:\Users\dev\AppData\Local",
            None,
            &roots,
            |_| Ok(DirState::NonEmptyOther),
            false,
        )
        .err()
        .map(|e| e.0),
        Some("system_path")
    );
    // Default new install location (%LOCALAPPDATA%\Programs\anclav) is allowed.
    assert!(
        normalize_with_probe(
            r"C:\Users\dev\AppData\Local\Programs\anclav",
            None,
            &roots,
            no_dir,
            false,
        )
        .is_ok()
    );
    // Legacy NSIS migration: allowed when installed_dir is already located there.
    assert!(
        normalize_with_probe(
            r"C:\Users\dev\AppData\Local\anclav",
            Some(r"c:/users/dev/appdata/local/anclav/"),
            &roots,
            no_dir,
            false,
        )
        .is_ok()
    );
    // Legacy NSIS migration does not open arbitrary child paths under user_data_dir.
    assert_eq!(
        normalize_with_probe(
            r"C:\Users\dev\AppData\Local\anclav\nested",
            Some(r"C:\Users\dev\AppData\Local\anclav"),
            &roots,
            no_dir,
            false,
        )
        .err()
        .map(|e| e.0),
        Some("system_path")
    );
}

#[test]
fn handles_cjk_and_cyrillic_paths_without_utf8_boundary_panic() {
    let no_dir = |_: &Path| Ok(DirState::Missing);

    let cjk_roots = SystemRoots {
        system_root: r"C:\Windows".to_owned(),
        program_files: vec![r"C:\Program Files".to_owned(), r"C:\Program Files (x86)".to_owned()],
        user_profile: Some(r"C:\Users\中文".to_owned()),
        user_data_dir: Some(r"C:\Users\中文\AppData\Local\anclav".to_owned()),
    };
    assert_eq!(
        normalize_with_probe(r"C:\Users\中文\AppData\Local\anclav", None, &cjk_roots, no_dir, false)
            .err()
            .map(|e| e.0),
        Some("system_path")
    );
    assert!(
        normalize_with_probe(r"C:\Users\中文\AppData\Local\Programs\anclav", None, &cjk_roots, no_dir, false)
            .is_ok()
    );

    let cyr_roots = SystemRoots {
        system_root: r"C:\Windows".to_owned(),
        program_files: vec![r"C:\Program Files".to_owned(), r"C:\Program Files (x86)".to_owned()],
        user_profile: Some(r"C:\Users\Иван".to_owned()),
        user_data_dir: Some(r"C:\Users\Иван\AppData\Local\anclav".to_owned()),
    };
    assert!(
        normalize_with_probe(r"C:\Users\Иван\AppData\Local\Programs\anclav", None, &cyr_roots, no_dir, false)
            .is_ok()
    );
    assert!(normalize_with_probe(r"C:\Программы\anclav", None, &cyr_roots, no_dir, false).is_ok());
    assert!(!equals_or_child(r"C:\Программы\anclav", r"C:\Windows"));
    assert!(!equals_or_child(r"C:\Программы\anclav", r"C:\Program Files"));
    assert!(equals_or_child(r"C:\Users\中文\AppData\Local\anclav\sub", r"C:\Users\中文\AppData\Local\anclav"));
}

#[test]
fn auto_appends_anclav_and_preserves_not_writable_error() {
    let roots = test_roots();
    let (n1, a1) = normalize_with_probe(r"d:/Apps/", None, &roots, |_| Ok(DirState::NonEmptyOther), false).expect("append");
    assert_eq!((n1.as_str(), a1), (r"D:\Apps\anclav", true));
    let (n2, a2) = normalize_with_probe(r"D:\Apps\Anclav", None, &roots, |_| Ok(DirState::NonEmptyOther), false).expect("keep end");
    assert_eq!((n2.as_str(), a2), (r"D:\Apps\Anclav", false));
    let (n3, a3) = normalize_with_probe(r"D:\Custom", None, &roots, |_| Ok(DirState::ExistingAnclav), false).expect("keep marker");
    assert_eq!((n3.as_str(), a3), (r"D:\Custom", false));
    let (n4, a4) = normalize_with_probe(r"D:\Custom", Some(r"d:/custom/"), &roots, |_| Ok(DirState::NonEmptyOther), false).expect("keep installed");
    assert_eq!((n4.as_str(), a4), (r"D:\Custom", false));

    // Do not swallow not_writable when probing the auto-appended `\anclav` child.
    let probe_blocked_child = |p: &Path| {
        if p.to_string_lossy().ends_with(r"\anclav") {
            Err("not_writable")
        } else {
            Ok(DirState::NonEmptyOther)
        }
    };
    let err = normalize_with_probe(r"D:\Apps", None, &roots, probe_blocked_child, false)
        .expect_err("must propagate not_writable");
    assert_eq!(err.0, "not_writable");
    assert!(err.2, "auto_appended flag preserved");
}

#[test]
fn probe_dir_fs_and_check_dir_writable_work_on_tempdir() {
    let tmp = tempfile::tempdir().expect("tempdir");
    assert!(check_dir_writable(tmp.path()).is_ok());
    assert_eq!(probe_dir_fs(tmp.path()), Ok(DirState::Empty));
    fs::write(tmp.path().join("notes.txt"), b"hi").expect("write");
    assert_eq!(probe_dir_fs(tmp.path()), Ok(DirState::NonEmptyOther));
    fs::write(tmp.path().join(DESKTOP_EXE), b"exe").expect("write exe");
    assert_eq!(probe_dir_fs(tmp.path()), Ok(DirState::ExistingAnclav));
}
