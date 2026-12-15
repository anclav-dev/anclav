use super::*;

#[test]
fn imported_image_becomes_current() {
    let build = tempfile::tempdir().unwrap();
    for f in FILES.into_iter().chain([BROWSER_LAYER]) {
        fs::write(build.path().join(f), f).unwrap();
    }
    let m = ImageManifest {
        os: "Debian".into(),
        kernel_release: "6.12.0".into(),
        kernel_format: "raw".into(),
        root_partition: 1,
        base_fs_uuid: "u1".into(),
        base_part_uuid: "u2".into(),
        built_at: "2026-12-08T09:41:19Z".into(),
        packages: 1,
        guest_protocol: Some(1),
        browser_version: Some("v159.0-beta.43".into()),
    };
    json::write(&build.path().join(MANIFEST), &m).unwrap();
    let home = tempfile::tempdir().unwrap();
    let images = FsImages::new(Layout::new(home.path()));
    assert_eq!(images.current().unwrap(), None, "none before an import");
    assert_eq!(images.current_info().unwrap(), None);
    fs::remove_file(build.path().join(SYSTEM_LAYER)).unwrap();
    let err = images.import(build.path()).unwrap_err().to_string();
    assert!(err.contains("system.img"), "{err}");
    assert_eq!(
        images.current().unwrap(),
        None,
        "an incomplete build is not imported"
    );
    fs::write(build.path().join(SYSTEM_LAYER), SYSTEM_LAYER).unwrap();
    fs::remove_file(build.path().join(BROWSER_LAYER)).unwrap();
    let bare = images.import(build.path()).unwrap();
    assert_eq!(
        images.current().unwrap().unwrap().browser_layer,
        None,
        "the browser is optional"
    );
    // Re-importing the same id swaps atomically over the existing directory without leftovers.
    fs::write(build.path().join(BROWSER_LAYER), BROWSER_LAYER).unwrap();
    let id = images.import(build.path()).unwrap();
    assert_eq!(id, bare);
    assert_eq!(id, "debian-13-20261208t094119z");
    for entry in fs::read_dir(images.layout.images()).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        assert!(!name.contains(".importing-"), "leftover staging dir: {name}");
        assert!(!name.contains(".backup-"), "leftover backup dir: {name}");
    }
    let cur = images.current().unwrap().unwrap();
    assert_eq!(cur.kernel_release, "6.12.0");
    assert_eq!(fs::read_to_string(&cur.initrd).unwrap(), "initrd.img");
    assert!(cur.fits(1) && !cur.fits(2));
    assert_eq!(
        cur.browser_layer,
        Some(images.layout.images().join(&id).join(BROWSER_LAYER))
    );
    let info = images.current_info().unwrap().unwrap();
    assert_eq!(
        (info.id.as_str(), info.rootfs_bytes),
        (id.as_str(), "rootfs.raw".len() as u64)
    );
    assert!(info.fits(1) && !info.fits(2));
    assert!(info.has_browser_layer);
    assert_eq!(
        images.current_browser_version().unwrap().as_deref(),
        Some("v159.0-beta.43")
    );
}

#[test]
fn the_current_image_and_paths_outside_are_never_removed() {
    let home = tempfile::tempdir().unwrap();
    let images = FsImages::new(Layout::new(home.path()));
    let root = images.layout.images();
    for id in ["old", "new", ".new.importing"] {
        fs::create_dir_all(root.join(id)).unwrap();
        fs::write(root.join(id).join("rootfs.raw"), vec![1u8; 10_000]).unwrap();
    }
    fs::write(root.join(CURRENT), "new").unwrap();
    let stored = images.stored().unwrap();
    let ids: Vec<&str> = stored.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids, ["new", "old"], "an import under way is not an image yet");
    assert!(stored[1].bytes >= 10_000, "{stored:?}");
    assert_eq!(stored[1].folder, root.join("old"));
    assert!(images.remove("new").is_err());
    for bad in ["", "..", "../profiles", ".new.importing"] {
        assert!(images.remove(bad).is_err(), "{bad:?}");
    }
    images.remove("old").unwrap();
    assert!(!root.join("old").exists() && root.join("new").exists());
    images.remove("old").unwrap();
}

#[test]
fn import_checked_refuses_mismatch_before_touching_stored_images_or_current() {
    let write_build = |dir: &Path, built_at: &str, protocol: Option<u32>, tag: &str| {
        for f in FILES {
            fs::write(dir.join(f), format!("{f}:{tag}")).unwrap();
        }
        let m = ImageManifest {
            os: "Debian".into(),
            kernel_release: "6.12.0".into(),
            kernel_format: "raw".into(),
            root_partition: 1,
            base_fs_uuid: "u1".into(),
            base_part_uuid: "u2".into(),
            built_at: built_at.into(),
            packages: 1,
            guest_protocol: protocol,
            browser_version: None,
        };
        json::write(&dir.join(MANIFEST), &m).unwrap();
    };
    let home = tempfile::tempdir().unwrap();
    let images = FsImages::new(Layout::new(home.path()));
    let existing_build = tempfile::tempdir().unwrap();
    write_build(existing_build.path(), "2026-12-08T09:41:19Z", Some(7), "orig");
    let existing_id = images.import(existing_build.path()).unwrap();

    // Mismatch: claims existing image's built_at while caller expects a newer id.
    let bad_id = tempfile::tempdir().unwrap();
    write_build(bad_id.path(), "2026-12-08T09:41:19Z", Some(7), "tampered");
    let err = images
        .import_checked(bad_id.path(), "debian-13-20261210t071538z", 7)
        .unwrap_err();
    assert_eq!(
        err.downcast_ref::<ReleaseRefusal>(),
        Some(&ReleaseRefusal::Untrusted)
    );

    // Mismatch: expected id matches, but guest_protocol disagrees (wrong or absent).
    for proto in [Some(8), None] {
        let bad_proto = tempfile::tempdir().unwrap();
        write_build(bad_proto.path(), "2026-12-10T07:15:38Z", proto, "wrong-proto");
        let err = images
            .import_checked(bad_proto.path(), "debian-13-20261210t071538z", 7)
            .unwrap_err();
        assert_eq!(
            err.downcast_ref::<ReleaseRefusal>(),
            Some(&ReleaseRefusal::Untrusted)
        );
    }

    // Neither current nor the existing image's files nor any new folder were touched.
    let cur = images.current().unwrap().unwrap();
    assert_eq!(cur.id, existing_id);
    assert_eq!(fs::read_to_string(&cur.kernel).unwrap(), "vmlinuz:orig");
    assert!(!images.layout.images().join("debian-13-20261210t071538z").exists());
}
