use super::*;

#[test]
fn manifest_removal_never_deletes_unrelated_user_files_or_traverses() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let outside = tmp.path().join("outside.txt");
    fs::write(&outside, b"must-survive").expect("outside");
    let dir = tmp.path().join("install");
    fs::create_dir_all(dir.join("sub")).expect("mkdir");
    fs::create_dir_all(dir.join("empty_sub")).expect("mkdir");
    fs::write(dir.join(DESKTOP_EXE), b"app").expect("app");
    fs::write(dir.join("sub/asset.bin"), b"asset").expect("asset");
    fs::write(dir.join("empty_sub/only.bin"), b"only").expect("only");
    fs::write(dir.join("user-notes.txt"), b"keep-me").expect("user");
    fs::write(dir.join("sub/user-extra.txt"), b"keep-nested").expect("nested");

    let manifest = InstallManifest {
        version: "0.3.9".into(),
        files: vec![
            DESKTOP_EXE.into(),
            "sub/asset.bin".into(),
            "empty_sub/only.bin".into(),
            "../outside.txt".into(),
        ],
        desktop_shortcut: false,
        start_menu: true,
        add_to_path: true,
    };
    write_manifest(&dir, &manifest).expect("write manifest");
    remove_manifest_files(&dir, false).expect("remove");

    assert!(!dir.join(DESKTOP_EXE).exists() && !dir.join("sub/asset.bin").exists());
    assert!(!dir.join("empty_sub").exists() && !dir.join(MANIFEST_FILE).exists());
    assert_eq!(fs::read(dir.join("user-notes.txt")).expect("keep"), b"keep-me");
    assert_eq!(fs::read(dir.join("sub/user-extra.txt")).expect("keep"), b"keep-nested");
    assert_eq!(fs::read(&outside).expect("outside"), b"must-survive");
}

#[test]
fn validate_existing_install_dir_rejects_unsafe_registry_paths() {
    for bad in [
        r"\\evil\share\anclav",
        r"\\.\pipe\anclav",
        r"C:\Apps\..\evil",
        r"C:\Apps\anclav:ads",
        r"relative\anclav",
        "",
    ] {
        assert!(
            validate_existing_install_dir(Path::new(bad)).is_err(),
            "must reject {bad:?}"
        );
    }
    // Worker must be a safe no-op on rejected paths.
    run_uninstall_worker(Path::new(r"\\evil\share\anclav"), None);
}

#[test]
fn uninstall_worker_cleans_uninstaller_and_preserves_non_empty_dir() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().join("app");
    fs::create_dir_all(&dir).expect("mkdir");
    fs::write(dir.join(UNINSTALLER_EXE), b"u").expect("u");
    fs::write(dir.join(MANIFEST_FILE), b"{}").expect("m");
    #[cfg(windows)]
    run_uninstall_worker(&dir, None);
    #[cfg(not(windows))]
    cleanup_uninstaller_files(&dir, None);
    assert!(!dir.exists(), "empty install dir should be removed");

    let dir2 = tmp.path().join("app2");
    fs::create_dir_all(&dir2).expect("mkdir");
    fs::write(dir2.join(UNINSTALLER_EXE), b"u").expect("u");
    fs::write(dir2.join("keep.txt"), b"x").expect("keep");
    #[cfg(windows)]
    run_uninstall_worker(&dir2, None);
    #[cfg(not(windows))]
    cleanup_uninstaller_files(&dir2, None);
    assert!(!dir2.join(UNINSTALLER_EXE).exists() && dir2.join("keep.txt").exists());
}

#[test]
fn self_uninstaller_detection_requires_matching_filename_and_dir() {
    let dir = Path::new(r"C:\Users\dev\AppData\Local\Programs\anclav");
    assert!(is_self_uninstaller(
        Path::new(r"C:\Users\dev\AppData\Local\Programs\anclav\anclav-uninstall.exe"),
        dir
    ));
    assert!(is_self_uninstaller(
        Path::new(r"c:/users/dev/appdata/local/programs/anclav/ANCLAV-UNINSTALL.EXE"),
        dir
    ));
    assert!(!is_self_uninstaller(
        Path::new(r"C:\Users\dev\AppData\Local\Programs\anclav\anclav-setup.exe"),
        dir
    ));
    assert!(!is_self_uninstaller(
        Path::new(r"D:\Other\anclav-uninstall.exe"),
        dir
    ));
}

#[test]
fn ensure_uninstaller_present_tracks_preexisting_uninstaller_in_files() {
    let tmp = tempfile::tempdir().expect("tempdir");
    fs::write(tmp.path().join(UNINSTALLER_EXE), b"stub").expect("write");
    let mut files = vec![DESKTOP_EXE.to_owned()];
    ensure_uninstaller_present(tmp.path(), &mut files).expect("ensure");
    assert!(files.iter().any(|f| f.eq_ignore_ascii_case(UNINSTALLER_EXE)));
}

#[test]
fn remove_stale_files_and_dir_tree_safe_clean_targets() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().join("app");
    fs::create_dir_all(dir.join("sub")).expect("mkdir");
    fs::write(dir.join("old.dll"), b"old").expect("old");
    fs::write(dir.join("keep.dll"), b"keep").expect("keep");
    remove_stale_files(&dir, &["old.dll".into(), "keep.dll".into()], &["keep.dll".into()]);
    assert!(!dir.join("old.dll").exists() && dir.join("keep.dll").exists());

    fs::write(dir.join("sub/a.bin"), b"a").expect("a");
    remove_dir_tree_safe(&dir).expect("remove tree");
    assert!(!dir.exists());
}
