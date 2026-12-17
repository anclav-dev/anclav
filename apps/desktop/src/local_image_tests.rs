use super::*;
use anclav_domain::{IMAGE_BROWSER_LAYER, IMAGE_FILES, IMAGE_MANIFEST};
use anclav_store_fs::{ImageManifest, Layout};

fn write_image(dir: &Path, protocol: Option<u32>, with_browser: bool) {
    fs::create_dir_all(dir).unwrap();
    for f in IMAGE_FILES {
        fs::write(dir.join(f), format!("data:{f}")).unwrap();
    }
    if with_browser {
        fs::write(dir.join(IMAGE_BROWSER_LAYER), "browser").unwrap();
    }
    let manifest = ImageManifest {
        os: "Debian".into(),
        kernel_release: "6.12.48".into(),
        kernel_format: "raw".into(),
        root_partition: 1,
        base_fs_uuid: "u1".into(),
        base_part_uuid: "u2".into(),
        built_at: "2026-12-12T03:00:00Z".into(),
        packages: 10,
        guest_protocol: protocol,
        browser_version: None,
    };
    fs::write(dir.join(IMAGE_MANIFEST), serde_json::to_vec(&manifest).unwrap()).unwrap();
}

fn private_tempdir() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    if fs::canonicalize(dir.path()).is_ok_and(|p| anclav_store_fs::only_ours_from_root(&p)) {
        return dir;
    }
    // On Linux `/tmp` is `01777` (world-writable), so `only_ours_from_root` rightly
    // rejects tempdirs created there. Place the fixture under Cargo's `OUT_DIR`,
    // whose ancestors are owned by root or the current user without world-write.
    let dir = tempfile::tempdir_in(env!("OUT_DIR")).unwrap();
    close_all(dir.path());
    dir
}

#[test]
fn discovers_env_repo_and_legacy_candidates_and_requires_repo_marker() {
    let root = private_tempdir();
    let own_home = root.path().join("own");
    let own_images = own_home.join("images");
    write_image(&own_images.join("cur"), Some(7), true);

    let fake_home = root.path().join("home");
    let legacy_root = fake_home.join(LEGACY_IMAGES_SUBPATH);
    let legacy_img = legacy_root.join("debian-13-20261212t030000z");
    write_image(&legacy_img, Some(7), true);
    fs::write(legacy_root.join(CURRENT_FILE), "debian-13-20261212t030000z\n").unwrap();

    // A non-repo directory (e.g. ~/Downloads/build/image) without Cargo.toml is ignored.
    let downloads = root.path().join("Downloads");
    let app_exe = downloads.join("anclav.app/Contents/MacOS/anclav-desktop");
    fs::create_dir_all(app_exe.parent().unwrap()).unwrap();
    fs::write(&app_exe, "bin").unwrap();
    write_image(&downloads.join("build/image"), Some(7), false);
    let from_downloads = discover_in(&own_images, 7, None, Some(&app_exe), None);
    assert!(from_downloads.is_empty(), "non-repo ancestor must not be probed");

    // A real repo with Cargo.toml IS probed for build/image.
    let repo = root.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    fs::write(repo.join(REPO_MARKER), "[workspace]\n").unwrap();
    let exe = repo.join("target/debug/anclav-desktop");
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::write(&exe, "bin").unwrap();
    let repo_img = repo.join("build/image");
    write_image(&repo_img, Some(7), false);

    // Wrong protocol candidate in env is ignored; falls through to repo build/image and legacy.
    let wrong_proto = root.path().join("wrong-proto");
    write_image(&wrong_proto, Some(6), false);

    close_all(root.path());
    let found = discover_in(&own_images, 7, Some(&wrong_proto), Some(&exe), Some(&fake_home));
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].canonical, fs::canonicalize(&repo_img).unwrap());
    assert!(!found[0].info.has_browser);
    assert_eq!(found[1].canonical, fs::canonicalize(&legacy_img).unwrap());
    assert!(found[1].info.has_browser);

    // Passing own_images via env is excluded.
    let own_only = discover_in(&own_images, 7, Some(&own_images.join("cur")), None, None);
    assert!(own_only.is_empty());
}

/// Everything under `dir` the person's alone, whatever the umask.
fn close_all(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o755)).unwrap();
    for e in fs::read_dir(dir).unwrap().flatten() {
        if e.file_type().unwrap().is_dir() {
            close_all(&e.path());
        } else {
            fs::set_permissions(e.path(), fs::Permissions::from_mode(0o644)).unwrap();
        }
    }
}

#[test]
fn a_repo_or_image_folder_others_can_write_is_never_offered() {
    use std::os::unix::fs::PermissionsExt;
    let root = private_tempdir();
    let shared = root.path().join("shared");
    let exe = shared.join(".mount_anclavX/usr/bin/anclav-desktop");
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::write(shared.join(REPO_MARKER), "[workspace]\n").unwrap();
    write_image(&shared.join("build/image"), Some(7), true);
    close_all(root.path());
    let own = root.path().join("own/images");
    assert_eq!(
        discover_in(&own, 7, None, Some(&exe), None).len(),
        1,
        "the person's own repo"
    );

    let open = |p: &Path, mode| fs::set_permissions(p, fs::Permissions::from_mode(mode)).unwrap();
    open(&shared, 0o777);
    assert!(
        discover_in(&own, 7, None, Some(&exe), None).is_empty(),
        "a folder anyone can write"
    );
    open(&shared, 0o755);
    open(&shared.join("build/image"), 0o777);
    assert!(
        discover_in(&own, 7, None, Some(&exe), None).is_empty(),
        "a shared image folder"
    );
}

#[test]
fn symlink_escape_and_invalid_image_ids_are_rejected_and_display_path_is_component_safe() {
    let root = private_tempdir();
    let fake_home = root.path().join("home");
    let legacy_root = fake_home.join(LEGACY_IMAGES_SUBPATH);
    let outside = root.path().join("outside");
    write_image(&outside, Some(7), true);
    fs::create_dir_all(&legacy_root).unwrap();

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, legacy_root.join("debian-13-20261212t030000z")).unwrap();
        fs::write(legacy_root.join(CURRENT_FILE), "debian-13-20261212t030000z").unwrap();
        assert!(
            read_current_subdir(&legacy_root).is_none(),
            "symlink escape refused"
        );
    }

    for bad in ["../outside", "UPPER", ".hidden", "a/b", ""] {
        fs::write(legacy_root.join(CURRENT_FILE), bad).unwrap();
        assert!(read_current_subdir(&legacy_root).is_none(), "{bad:?}");
    }

    // Path-component prefix check: /Users/al must not corrupt /Users/alice/foo.
    let home = Path::new("/Users/al");
    assert_eq!(
        display_path(Path::new("/Users/alice/foo"), Some(home)),
        "/Users/alice/foo"
    );
    assert_eq!(display_path(Path::new("/Users/al/foo"), Some(home)), "~/foo");
    assert_eq!(display_path(Path::new("/Users/al"), Some(home)), "~");
}

#[test]
fn resolve_allowed_rejects_arbitrary_paths_and_import_checked_preserves_source() {
    let root = private_tempdir();
    let own_home = root.path().join("own");
    let source = root.path().join("src-image");
    let unapproved = root.path().join("other-image");
    write_image(&source, Some(7), true);
    write_image(&unapproved, Some(7), true);

    let candidates = discover_in(&own_home.join("images"), 7, Some(&source), None, None);
    assert!(resolve_allowed(&candidates, &unapproved).is_none());
    let cand = resolve_allowed(&candidates, &source).expect("discovered candidate allowed");

    let images = FsImages::new(Layout::new(&own_home));
    let imported_id = images.import_checked(&cand.canonical, &cand.info.id, 7).unwrap();
    assert_eq!(imported_id, "debian-13-20261212t030000z");
    for f in IMAGE_FILES {
        assert_eq!(fs::read_to_string(source.join(f)).unwrap(), format!("data:{f}"));
    }
}
