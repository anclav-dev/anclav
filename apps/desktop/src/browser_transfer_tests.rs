use anclav_store_fs::native_host::install_in;

use super::*;
use crate::error::ErrorKind;

const NOW: u64 = 1_800_000_000;

/// A browser installed here or not, not running.
fn found(installed: bool) -> Found {
    Found {
        installed,
        started_unix: None,
    }
}

#[test]
fn maps_native_host_errors_to_typed_codes() {
    let chrome = map_native_host_error(NativeHostError::InvalidChromeId);
    assert_eq!(
        (chrome.kind, chrome.code),
        (ErrorKind::Invalid, Code::NativeHostValue)
    );
    assert_eq!(chrome.params.get("why").map(String::as_str), Some("chromeId"));

    let firefox = map_native_host_error(NativeHostError::InvalidFirefoxId);
    assert_eq!(
        (firefox.kind, firefox.code),
        (ErrorKind::Invalid, Code::NativeHostValue)
    );
    assert_eq!(firefox.params.get("why").map(String::as_str), Some("firefoxId"));

    let invalid_path = map_native_host_error(NativeHostError::InvalidPath("bad".into()));
    assert_eq!(
        (invalid_path.kind, invalid_path.code),
        (ErrorKind::Failed, Code::Failed)
    );
    assert_eq!(invalid_path.params.get("detail").map(String::as_str), Some("bad"));

    let io = map_native_host_error(NativeHostError::Io(std::io::Error::other("disk full")));
    assert_eq!((io.kind, io.code), (ErrorKind::Failed, Code::Failed));
    assert!(io.params.get("detail").is_some_and(|d| d.contains("disk full")));
}

#[test]
fn status_view_tracks_wrapper_browsers_and_shortens_home_path() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let data = tmp.path().join("data");
    let cli = tmp.path().join("anclav");
    let ext = home.join(EXTENSION_SUBPATH);
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&ext).unwrap();
    fs::write(&cli, "#!/bin/sh\n").unwrap();

    let before = status_view(
        (&home, &data),
        &cli,
        Some(&ext),
        &|app| found(app.id == "brave"),
        NOW,
    );
    assert!(before.cli_ready);
    assert!(!before.wrapper_installed);
    assert!(before.extension_available);
    assert_eq!(
        before.extension_display_path,
        Some(display_path(&data.join(EXTENSION_COPY_DIR), &home)),
        "the person loads the copy that carries this computer's Firefox id"
    );
    assert_eq!(before.default_extension_id, DEFAULT_CHROME_ID);
    let own = firefox_addon_id(&data).unwrap();
    assert_eq!(before.default_firefox_id, own);
    assert_ne!(own, "transfer@anclav.dev");
    let ids: Vec<_> = before.browsers.iter().map(|b| b.id).collect();
    assert_eq!(
        ids.len(),
        BROWSER_APPS.iter().filter(|a| a.target().is_some()).count()
    );
    assert!(ids.contains(&"edge") && ids.contains(&"firefox-dev"), "{ids:?}");
    let edge = before.browsers.iter().find(|b| b.id == "edge").unwrap();
    assert_eq!((edge.kind, edge.extensions_page), ("chrome", "edge://extensions"));
    assert!(
        before
            .browsers
            .iter()
            .all(|b| !b.installed && !b.valid_wrapper && b.seen.is_none())
    );
    let present: Vec<_> = before
        .browsers
        .iter()
        .filter(|b| b.present)
        .map(|b| b.id)
        .collect();
    assert_eq!(present, ["brave"]);
    let copy = data.join(EXTENSION_COPY_DIR);
    assert_eq!(before.extension_path.as_deref(), copy.to_str());
    assert_eq!(
        before.firefox_manifest_path.as_deref(),
        copy.join("firefox/manifest.json").to_str()
    );
    assert_eq!(before.extension_version, None, "no copy made yet");

    let chrome_id = "abcdefghijklmnopabcdefghijklmnop";
    install_in(&home, &data, &cli, Some(chrome_id), None).unwrap();

    anclav_store_fs::native_host::record_extension_contact(&data, "firefox", "0.2.0.5", NOW).unwrap();
    let installed = status_view((&home, &data), &cli, None, &|_| found(true), NOW + 60);
    assert!(installed.extension_path.is_none());
    let seen: Vec<_> = installed
        .browsers
        .iter()
        .filter_map(|b| b.seen.as_ref().map(|v| (b.id, v.version.as_str())))
        .collect();
    assert_eq!(seen, [("firefox", "0.2.0.5")]);
    let zen = installed.browsers.iter().find(|b| b.id == "zen").unwrap();
    assert!(zen.installed && zen.valid_wrapper, "Zen reads Firefox's folder");
    assert!(installed.wrapper_installed);
    assert!(!installed.extension_available);
    assert!(installed.extension_display_path.is_none());
    let chrome = installed.browsers.iter().find(|b| b.id == "chrome").unwrap();
    assert_eq!(chrome.kind, "chrome");
    assert!(chrome.installed && chrome.valid_wrapper);
    assert_eq!(chrome.allowed_id.as_deref(), Some(chrome_id));
    let firefox = installed.browsers.iter().find(|b| b.id == "firefox").unwrap();
    assert_eq!(firefox.kind, "firefox");
    assert!(firefox.installed && firefox.valid_wrapper);
    assert_eq!(firefox.allowed_id, Some(own));

    uninstall_in(&home, &data).unwrap();
    let after = status_view(
        (&home, &data),
        &tmp.path().join("missing-cli"),
        Some(&ext),
        &|_| found(false),
        NOW,
    );
    assert!(!after.cli_ready);
    assert!(!after.wrapper_installed);
    assert!(
        after
            .browsers
            .iter()
            .all(|b| !b.installed && !b.present && b.seen.is_none())
    );
}

#[test]
fn display_path_shortens_only_a_whole_home_prefix() {
    // Component-safe prefix shortening: /Users/al does not strip /Users/alice/ext.
    assert_eq!(
        display_path(Path::new("/Users/alice/ext"), Path::new("/Users/al")),
        "/Users/alice/ext"
    );
    assert_eq!(
        display_path(Path::new("/Users/al/ext"), Path::new("/Users/al")),
        "~/ext"
    );
}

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

fn private_tempdir() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    if fs::canonicalize(dir.path()).is_ok_and(|p| anclav_store_fs::only_ours_from_root(&p)) {
        return dir;
    }
    let dir = tempfile::tempdir_in(env!("OUT_DIR")).unwrap();
    close_all(dir.path());
    dir
}

#[test]
fn extension_dir_finds_bundled_and_repo_checkouts_only() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = private_tempdir();

    // Non-repo ancestor without Cargo.toml is ignored.
    let downloads = tmp.path().join("Downloads");
    let app_exe = downloads.join("anclav.app/Contents/MacOS/anclav-desktop");
    fs::create_dir_all(app_exe.parent().unwrap()).unwrap();
    fs::write(&app_exe, "bin").unwrap();
    let stray_ext = downloads.join(EXTENSION_SUBPATH);
    fs::create_dir_all(&stray_ext).unwrap();
    fs::write(stray_ext.join(EXTENSION_MANIFEST), "{}").unwrap();
    assert!(extension_dir_from(&app_exe).is_none());

    // macOS .app layout: Contents/MacOS/... -> Contents/Resources/extensions/session-transfer.
    let bundled = downloads
        .join("anclav.app/Contents/Resources")
        .join(EXTENSION_SUBPATH);
    fs::create_dir_all(&bundled).unwrap();
    assert!(extension_dir_from(&app_exe).is_none());
    fs::write(bundled.join(EXTENSION_MANIFEST), "{}").unwrap();
    assert_eq!(
        extension_dir_from(&app_exe),
        Some(bundled.canonicalize().unwrap())
    );

    // Linux AppImage layout: .../usr/bin/anclav-desktop -> .../usr/share/anclav/extensions/session-transfer.
    let appimage_exe = tmp.path().join("appdir/usr/bin/anclav-desktop");
    let appimage_addon = tmp
        .path()
        .join("appdir/usr/share/anclav")
        .join(EXTENSION_SUBPATH);
    fs::create_dir_all(appimage_exe.parent().unwrap()).unwrap();
    fs::write(&appimage_exe, "bin").unwrap();
    fs::create_dir_all(&appimage_addon).unwrap();
    assert!(extension_dir_from(&appimage_exe).is_none());
    fs::write(appimage_addon.join(EXTENSION_MANIFEST), "{}").unwrap();
    assert_eq!(
        extension_dir_from(&appimage_exe),
        Some(appimage_addon.canonicalize().unwrap())
    );

    // Linux .deb layout: .../usr/lib/anclav/anclav-desktop -> .../usr/share/anclav/...
    let deb_exe = tmp.path().join("deb/usr/lib/anclav/anclav-desktop");
    let deb_addon = tmp.path().join("deb/usr/share/anclav").join(EXTENSION_SUBPATH);
    fs::create_dir_all(deb_exe.parent().unwrap()).unwrap();
    fs::write(&deb_exe, "bin").unwrap();
    fs::create_dir_all(&deb_addon).unwrap();
    assert!(extension_dir_from(&deb_exe).is_none());
    fs::write(deb_addon.join(EXTENSION_MANIFEST), "{}").unwrap();
    assert_eq!(
        extension_dir_from(&deb_exe),
        Some(deb_addon.canonicalize().unwrap())
    );

    // Dev checkout ancestor with owned Cargo.toml and non-world-writable tree is found.
    let repo = tmp.path().join("repo");
    let checkout_bin = repo.join("target/debug/anclav-desktop");
    fs::create_dir_all(checkout_bin.parent().unwrap()).unwrap();
    fs::write(&checkout_bin, "bin").unwrap();
    fs::write(repo.join(REPO_MARKER), "[workspace]\n").unwrap();
    let repo_ext = repo.join(EXTENSION_SUBPATH);
    fs::create_dir_all(&repo_ext).unwrap();
    fs::write(repo_ext.join(EXTENSION_MANIFEST), "{}").unwrap();
    close_all(&repo);
    assert_eq!(
        extension_dir_from(&checkout_bin),
        Some(repo_ext.canonicalize().unwrap())
    );

    // A world-writable/sticky ancestor (like /tmp) must never hijack dev checkout discovery.
    fs::set_permissions(&repo, fs::Permissions::from_mode(0o1777)).unwrap();
    assert!(extension_dir_from(&checkout_bin).is_none());
    fs::set_permissions(&repo, fs::Permissions::from_mode(0o755)).unwrap();
    fs::set_permissions(repo.join(REPO_MARKER), fs::Permissions::from_mode(0o666)).unwrap();
    assert!(extension_dir_from(&checkout_bin).is_none());
    fs::set_permissions(repo.join(REPO_MARKER), fs::Permissions::from_mode(0o644)).unwrap();
}

#[test]
fn trim_opt_drops_blank_values_and_resolve_chrome_id_defaults_to_pinned_id() {
    assert_eq!(trim_opt(None), None);
    assert_eq!(trim_opt(Some("   ".into())), None);
    assert_eq!(trim_opt(Some(" abc ".into())), Some("abc".into()));
    assert_eq!(resolve_chrome_id(None), DEFAULT_CHROME_ID);
    assert_eq!(resolve_chrome_id(Some("   ".into())), DEFAULT_CHROME_ID);
    assert_eq!(
        resolve_chrome_id(Some(" abcdefghijklmnopabcdefghijklmnop ".into())),
        "abcdefghijklmnopabcdefghijklmnop"
    );
}

#[test]
fn a_browser_whose_extension_fell_silent_is_no_longer_taken_to_have_it() {
    let tmp = tempfile::tempdir().unwrap();
    let (home, data) = (tmp.path().join("home"), tmp.path().join("data"));
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&data).unwrap();
    anclav_store_fs::native_host::record_extension_contact(&data, "brave", "0.2.0.5", NOW).unwrap();
    let brave_at = |now, started_unix| {
        let here = Found {
            installed: true,
            started_unix,
        };
        status_view((&home, &data), Path::new("/x"), None, &|_| here, now)
            .browsers
            .into_iter()
            .find(|b| b.id == "brave")
            .unwrap()
    };
    let seen = |version: &str, lately, silent| {
        Some(SeenView {
            version: version.to_owned(),
            lately,
            silent,
        })
    };
    // Not opened for a day: unused, not a fault.
    assert_eq!(
        brave_at(NOW + QUIET_AFTER_SECS - 1, None).seen,
        seen("0.2.0.5", true, false)
    );
    assert_eq!(
        brave_at(NOW + QUIET_AFTER_SECS, None).seen,
        seen("0.2.0.5", false, false)
    );
    // Open for an hour since, without a word: the extension is gone.
    let later = NOW + QUIET_AFTER_SECS;
    assert_eq!(
        brave_at(later, Some(later - 60 * 60)).seen,
        seen("0.2.0.5", false, true)
    );
    let never = status_view((&home, &data), Path::new("/x"), None, &|_| found(true), NOW)
        .browsers
        .into_iter()
        .find(|b| b.id == "chrome")
        .unwrap();
    assert!(never.seen.is_none());
}

#[test]
fn every_id_let_in_is_listed_once_with_the_copys_own_marked() {
    let tmp = tempfile::tempdir().unwrap();
    let (home, data) = (tmp.path().join("home"), tmp.path().join("data"));
    let cli = tmp.path().join("anclav");
    fs::create_dir_all(&home).unwrap();
    fs::write(&cli, "#!/bin/sh\n").unwrap();
    let chrome_id = "abcdefghijklmnopabcdefghijklmnop";
    install_in(&home, &data, &cli, Some(chrome_id), None).unwrap();
    let own = firefox_addon_id(&data).unwrap();
    let view = status_view((&home, &data), &cli, None, &|_| found(true), NOW);
    let allowed: Vec<_> = view
        .allowed_ids
        .iter()
        .map(|v| (v.kind, v.id.as_str(), v.own))
        .collect();
    assert_eq!(
        allowed,
        [
            ("chrome", chrome_id, false),
            ("chrome", DEFAULT_CHROME_ID, true),
            ("firefox", own.as_str(), true)
        ]
    );
}
