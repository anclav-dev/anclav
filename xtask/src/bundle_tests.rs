use super::*;

fn populate_tree(dir: &Path, files: &[&str]) {
    fs::create_dir_all(dir).unwrap();
    for name in files {
        fs::write(dir.join(name), format!("content:{name}")).unwrap();
    }
    for lang in EXTENSION_LOCALES {
        let ldir = dir.join(EXTENSION_LOCALES_DIR).join(lang);
        fs::create_dir_all(&ldir).unwrap();
        fs::write(
            ldir.join(EXTENSION_LOCALE_FILE),
            format!(r#"{{"lang":{{"message":"{lang}"}}}}"#),
        )
        .unwrap();
    }
    for (sub, names) in EXTENSION_ASSETS {
        fs::create_dir_all(dir.join(sub)).unwrap();
        for name in names {
            fs::write(dir.join(sub).join(name), format!("asset:{name}")).unwrap();
        }
    }
}

fn populate_extension_src(src: &Path) {
    populate_tree(src, &EXTENSION_FILES);
    populate_tree(&src.join(EXTENSION_FIREFOX_DIR), &EXTENSION_FIREFOX_FILES);
}

#[test]
fn stage_extension_copies_allowlisted_files_and_locales_excluding_tests() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join(EXTENSION_SUBPATH);
    let stage = tmp.path().join(STAGE);
    let dst = stage.join(EXTENSION_SUBPATH);
    populate_extension_src(&src);
    fs::write(src.join("ignored.tmp"), "not bundled").unwrap();
    fs::create_dir_all(src.join("test")).unwrap();
    fs::write(src.join("test/helpers.test.mjs"), "test file").unwrap();

    fs::create_dir_all(&dst).unwrap();
    fs::write(dst.join("stale.js"), "old").unwrap();

    stage_extension(tmp.path(), &stage).unwrap();

    assert!(!dst.join("stale.js").exists());
    assert!(!dst.join("ignored.tmp").exists());
    assert!(!dst.join("test").exists());
    for name in EXTENSION_FILES {
        assert_eq!(
            fs::read_to_string(dst.join(name)).unwrap(),
            format!("content:{name}")
        );
    }
    assert!(dst.join("helpers.js").is_file());
    for lang in EXTENSION_LOCALES {
        assert_eq!(
            fs::read_to_string(
                dst.join(EXTENSION_LOCALES_DIR)
                    .join(lang)
                    .join(EXTENSION_LOCALE_FILE)
            )
            .unwrap(),
            format!(r#"{{"lang":{{"message":"{lang}"}}}}"#)
        );
    }
    for (sub, names) in EXTENSION_ASSETS {
        for name in names {
            assert_eq!(
                fs::read_to_string(dst.join(sub).join(name)).unwrap(),
                format!("asset:{name}")
            );
        }
    }
    let ff_dst = dst.join(EXTENSION_FIREFOX_DIR);
    for name in EXTENSION_FIREFOX_FILES {
        assert_eq!(
            fs::read_to_string(ff_dst.join(name)).unwrap(),
            format!("content:{name}")
        );
    }
}

#[test]
fn stage_extension_stages_real_repo_extension_without_tests() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let stage = tmp.path().join(STAGE);
    stage_extension(root, &stage).unwrap();

    let dst = stage.join(EXTENSION_SUBPATH);
    assert!(dst.join("helpers.js").is_file());
    assert!(dst.join("popup-icons.js").is_file());
    assert!(dst.join("popup-ui.js").is_file());
    assert!(!dst.join("test").exists());
    for lang in EXTENSION_LOCALES {
        assert!(
            dst.join(EXTENSION_LOCALES_DIR)
                .join(lang)
                .join(EXTENSION_LOCALE_FILE)
                .is_file(),
            "missing staged locale {lang}"
        );
    }
    for (sub, names) in EXTENSION_ASSETS {
        for name in names {
            assert!(dst.join(sub).join(name).is_file(), "missing staged {sub}/{name}");
        }
    }
    let ff_dst = dst.join(EXTENSION_FIREFOX_DIR);
    for name in EXTENSION_FIREFOX_FILES {
        assert!(ff_dst.join(name).is_file(), "missing staged firefox/{name}");
    }
    assert!(
        ff_dst
            .join(EXTENSION_LOCALES_DIR)
            .join("en")
            .join(EXTENSION_LOCALE_FILE)
            .is_file()
    );
    assert!(ff_dst.join(EXTENSION_ICONS_DIR).join("icon-128.png").is_file());
    assert!(
        ff_dst
            .join(EXTENSION_FONTS_DIR)
            .join("Geist-Medium.woff2")
            .is_file()
    );
}

#[test]
fn stage_extension_errors_when_source_file_or_locale_missing() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join(EXTENSION_SUBPATH);
    let stage = tmp.path().join(STAGE);
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("manifest.json"), "{}").unwrap();
    assert!(stage_extension(tmp.path(), &stage).is_err());

    populate_extension_src(&src);
    fs::remove_file(
        src.join(EXTENSION_LOCALES_DIR)
            .join("ja")
            .join(EXTENSION_LOCALE_FILE),
    )
    .unwrap();
    assert!(stage_extension(tmp.path(), &stage).is_err());
}

#[cfg(unix)]
#[test]
fn stage_extension_rejects_symlinks_in_source_locales_and_stage() {
    use std::os::unix::fs::symlink;

    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join(EXTENSION_SUBPATH);
    let stage = tmp.path().join(STAGE);
    populate_extension_src(&src);

    // Symlinked source file pointing outside must be rejected without touching stage.
    let outside = tmp.path().join("outside.json");
    fs::write(&outside, "{\"secret\":true}").unwrap();
    fs::remove_file(src.join("manifest.json")).unwrap();
    symlink(&outside, src.join("manifest.json")).unwrap();
    assert!(stage_extension(tmp.path(), &stage).is_err());
    assert!(!stage.join("extensions").exists());

    // Restore manifest.json, then symlink a locale messages.json file.
    fs::remove_file(src.join("manifest.json")).unwrap();
    fs::write(src.join("manifest.json"), "{}").unwrap();
    let locale_msg = src
        .join(EXTENSION_LOCALES_DIR)
        .join("en")
        .join(EXTENSION_LOCALE_FILE);
    fs::remove_file(&locale_msg).unwrap();
    symlink(&outside, &locale_msg).unwrap();
    assert!(stage_extension(tmp.path(), &stage).is_err());
    assert!(!stage.join("extensions").exists());

    // Restore locale file, then symlink an icon file.
    fs::remove_file(&locale_msg).unwrap();
    fs::write(&locale_msg, "{}").unwrap();
    let icon_path = src.join(EXTENSION_ICONS_DIR).join("icon-16.png");
    fs::remove_file(&icon_path).unwrap();
    symlink(&outside, &icon_path).unwrap();
    assert!(stage_extension(tmp.path(), &stage).is_err());
    assert!(!stage.join("extensions").exists());

    // Restore icon file, then symlink stage/extensions parent.
    fs::remove_file(&icon_path).unwrap();
    fs::write(&icon_path, "png").unwrap();
    let outside_dir = tmp.path().join("outside-dir");
    fs::create_dir_all(&outside_dir).unwrap();
    fs::create_dir_all(&stage).unwrap();
    symlink(&outside_dir, stage.join("extensions")).unwrap();
    assert!(stage_extension(tmp.path(), &stage).is_err());

    // Symlinked stage directory itself must also be rejected.
    let symlink_stage = tmp.path().join("symlink-stage");
    symlink(&outside_dir, &symlink_stage).unwrap();
    assert!(stage_extension(tmp.path(), &symlink_stage).is_err());
}

#[test]
fn stage_server_parts_creates_empty_dir_when_remote_parts_absent() {
    let tmp = tempfile::tempdir().unwrap();
    let stage = tmp.path().join(STAGE);
    let dst = stage.join(SERVER_PARTS_SUBPATH);
    fs::create_dir_all(&dst).unwrap();
    fs::write(dst.join("stale.tar.gz"), "old").unwrap();

    stage_server_parts(tmp.path(), &stage).unwrap();
    assert!(dst.is_dir());
    assert_eq!(fs::read_dir(&dst).unwrap().count(), 0);
}

#[test]
fn stage_server_parts_copies_manifest_and_allowlisted_tarballs() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join(REMOTE_PARTS_SRC);
    let stage = tmp.path().join(STAGE);
    let dst = stage.join(SERVER_PARTS_SUBPATH);
    fs::create_dir_all(&src).unwrap();
    let version = concat!(env!("CARGO_PKG_VERSION"), "+abc123");
    let tarball = format!("anclav-remote-{version}-arm64.tar.gz");
    fs::write(src.join(&tarball), b"tarball-bytes").unwrap();
    fs::write(src.join("stray.tmp"), b"ignored").unwrap();
    let manifest = format!(
        r#"{{"parts":[{{"arch":"arm64","version":"{version}","file":"{tarball}","sha256":"{}"}}]}}"#,
        "a".repeat(64)
    );
    fs::write(src.join(PARTS_MANIFEST), &manifest).unwrap();

    stage_server_parts(tmp.path(), &stage).unwrap();
    assert_eq!(fs::read_to_string(dst.join(PARTS_MANIFEST)).unwrap(), manifest);
    assert_eq!(fs::read(dst.join(&tarball)).unwrap(), b"tarball-bytes");
    assert!(!dst.join("stray.tmp").exists());
}

#[test]
fn stage_server_parts_refuses_parts_of_another_release() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join(REMOTE_PARTS_SRC);
    let stage = tmp.path().join(STAGE);
    fs::create_dir_all(&src).unwrap();
    let this = concat!(env!("CARGO_PKG_VERSION"), "+abc123");
    let this_file = concat!(
        "anclav-remote-",
        env!("CARGO_PKG_VERSION"),
        "+abc123-arm64.tar.gz"
    );
    let stale_file = "anclav-remote-0.0.1+88a95d9d82-arm64.tar.gz";
    let bare_file = concat!("anclav-remote-", env!("CARGO_PKG_VERSION"), "-arm64.tar.gz");
    let cases = [
        // Another release; this release without a build; a file of another
        // release; the file of another architecture.
        ("0.0.1+88a95d9d82", stale_file, "arm64"),
        (env!("CARGO_PKG_VERSION"), bare_file, "arm64"),
        (this, stale_file, "arm64"),
        (this, this_file, "x86_64"),
    ];
    for (version, file, arch) in cases {
        fs::write(src.join(file), b"tarball-bytes").unwrap();
        let manifest = format!(r#"{{"parts":[{{"arch":"{arch}","version":"{version}","file":"{file}"}}]}}"#);
        fs::write(src.join(PARTS_MANIFEST), manifest).unwrap();
        assert!(
            stage_server_parts(tmp.path(), &stage).is_err(),
            "{version} {file} {arch}"
        );
        assert!(!stage.join(SERVER_PARTS_SUBPATH).join(file).exists());
    }
}

#[cfg(unix)]
#[test]
fn stage_server_parts_rejects_symlinks_and_path_traversal() {
    use std::os::unix::fs::symlink;

    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join(REMOTE_PARTS_SRC);
    let stage = tmp.path().join(STAGE);
    fs::create_dir_all(&src).unwrap();

    // Path traversal in manifest is rejected.
    let bad_manifest =
        r#"{"parts":[{"arch":"arm64","version":"0.1.0+abc","file":"../escape.tar.gz","sha256":"0"}]}"#;
    fs::write(src.join(PARTS_MANIFEST), bad_manifest).unwrap();
    assert!(stage_server_parts(tmp.path(), &stage).is_err());

    // Symlinked tarball is rejected.
    let outside = tmp.path().join("outside.tar.gz");
    fs::write(&outside, b"secret").unwrap();
    let tarball = "anclav-remote-0.1.0+abc-arm64.tar.gz";
    symlink(&outside, src.join(tarball)).unwrap();
    let manifest = format!(r#"{{"parts":[{{"file":"{tarball}"}}]}}"#);
    fs::write(src.join(PARTS_MANIFEST), &manifest).unwrap();
    assert!(stage_server_parts(tmp.path(), &stage).is_err());

    // Restore regular tarball, then symlink stage/server-parts target.
    fs::remove_file(src.join(tarball)).unwrap();
    fs::write(src.join(tarball), b"ok").unwrap();
    let outside_dir = tmp.path().join("outside-dir");
    fs::create_dir_all(&outside_dir).unwrap();
    fs::create_dir_all(&stage).unwrap();
    symlink(&outside_dir, stage.join(SERVER_PARTS_SUBPATH)).unwrap();
    assert!(stage_server_parts(tmp.path(), &stage).is_err());
}

#[test]
fn parse_rpaths_extracts_only_lc_rpath_entries_and_classifies_bundle_paths() {
    let sample = "\
Load command 12
          cmd LC_LOAD_DYLIB
      cmdsize 56
         name @rpath/libkrun.1.dylib (offset 24)
Load command 18
          cmd LC_RPATH
      cmdsize 48
         path @executable_path/../Frameworks (offset 12)
Load command 19
          cmd LC_RPATH
      cmdsize 80
         path /Users/alice/Code/My Repo/enclave/build/libkrun/lib (offset 12)
Load command 20
          cmd LC_ID_DYLIB
      cmdsize 48
         name /usr/lib/libSystem.B.dylib (offset 24)
";
    let rpaths = parse_rpaths(sample);
    assert_eq!(
        rpaths,
        vec![
            "@executable_path/../Frameworks".to_owned(),
            "/Users/alice/Code/My Repo/enclave/build/libkrun/lib".to_owned(),
        ]
    );
    assert!(is_bundle_rpath(&rpaths[0]));
    assert!(!is_bundle_rpath(&rpaths[1]));
    assert!(!is_bundle_rpath("/opt/homebrew/lib"));
    assert!(!is_bundle_rpath("@loader_path/../Frameworks"));
}
