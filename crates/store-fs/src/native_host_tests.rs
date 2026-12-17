use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

use serde_json::{Value, json};

use super::*;

/// The status of the four targets every install writes (the others need
/// their browser here).
fn core_status(home: &Path, data: &Path) -> Vec<BrowserHostStatus> {
    status_in(home, data)
        .into_iter()
        .filter(|s| TARGETS.iter().any(|t| t.id == s.id && t.always))
        .collect()
}

#[test]
fn manifest_install_and_uninstall_work_in_temp_dirs_and_reject_wildcards() {
    for bad in [
        "*",
        "chrome-extension://*/",
        "abc",
        "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
        "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz",
    ] {
        assert!(
            matches!(validate_chrome_id(bad), Err(NativeHostError::InvalidChromeId)),
            "chrome id {bad:?}"
        );
    }
    for bad in [
        "*",
        "transfer@*",
        "",
        "no-at-or-braces",
        "bad space@anclav.dev",
        "{not-a-valid-uuid}",
        "{12345678-1234-1234-1234-1234567890ag}",
        "a@b..com",
        ".a@anclav.dev",
        "a@b@anclav.dev",
        "a@-bad.dev",
        "a{x}@anclav.dev",
    ] {
        assert!(
            matches!(validate_firefox_id(bad), Err(NativeHostError::InvalidFirefoxId)),
            "firefox id {bad:?}"
        );
    }

    let valid_chrome = "abcdefghijklmnopabcdefghijklmnop";
    validate_chrome_id(valid_chrome).unwrap();
    validate_chrome_id(DEFAULT_CHROME_ID).unwrap();
    validate_firefox_id("transfer@anclav.dev").unwrap();
    validate_firefox_id("{12345678-1234-1234-1234-1234567890ab}").unwrap();

    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let data = tmp.path().join("data");
    let fake_bin = tmp.path().join("bin/anclav");
    fs::create_dir_all(fake_bin.parent().unwrap()).unwrap();
    fs::write(&fake_bin, "#!/bin/sh\n").unwrap();

    // Relative data_dir must be refused with InvalidPath.
    assert!(matches!(
        install_in(&home, Path::new("relative/data"), &fake_bin, None, None),
        Err(NativeHostError::InvalidPath(_))
    ));

    // Without --chrome-id: only Firefox manifest is installed (no wildcard Chromium manifest).
    let ff_only = install_in(&home, &data, &fake_bin, None, None).unwrap();
    assert_eq!(ff_only.manifests.len(), 1);
    let ff_json: Value = serde_json::from_str(&fs::read_to_string(&ff_only.manifests[0]).unwrap()).unwrap();
    assert_eq!(ff_json["name"], json!(HOST_NAME));
    assert_eq!(ff_json["type"], json!("stdio"));
    let own = firefox_addon_id(&data).unwrap();
    assert_eq!(ff_json["allowed_extensions"], json!([own]));
    assert_ne!(own, "transfer@anclav.dev", "never a fixed id anyone could claim");
    assert!(ff_json.get("allowed_origins").is_none());

    // With --chrome-id: Chrome, Brave, Chromium and Firefox manifests are installed.
    let both = install_in(&home, &data, &fake_bin, Some(valid_chrome), None).unwrap();
    assert_eq!(both.manifests.len(), 4);
    assert_eq!(existing_manifests(&home).len(), 4);

    let wrapper_text = fs::read_to_string(&both.wrapper).unwrap();
    assert!(wrapper_text.starts_with("#!/bin/sh\nexec '"));
    assert!(wrapper_text.ends_with("' native-host\n"));
    let mode = fs::metadata(&both.wrapper).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);

    for path in &both.manifests {
        let manifest_mode = fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(manifest_mode, 0o600);
        let text = fs::read_to_string(path).unwrap();
        assert!(!text.contains("\"*\""), "never allow wildcard origins");
        let parsed: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(parsed["path"], json!(both.wrapper.to_str().unwrap()));
        // The id asked for, and the one anclav's own copy carries.
        let ours = [valid_chrome, DEFAULT_CHROME_ID].map(|i| format!("chrome-extension://{i}/"));
        if let Some(origins) = parsed.get("allowed_origins") {
            assert_eq!(origins, &json!(ours));
        }
    }

    // Uninstall removes all manifests and wrapper cleanly and is idempotent.
    let removed = uninstall_in(&home, &data).unwrap();
    assert_eq!(removed.removed.len(), 5);
    assert!(existing_manifests(&home).is_empty());
    assert!(!both.wrapper.exists());
    let again = uninstall_in(&home, &data).unwrap();
    assert!(again.removed.is_empty());
}

#[test]
fn install_replaces_symlinks_without_following_and_owned_manifests_respects_custom_home() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let data_a = tmp.path().join("data-a");
    let data_b = tmp.path().join("data-b");
    let fake_bin = tmp.path().join("bin/anclav");
    fs::create_dir_all(fake_bin.parent().unwrap()).unwrap();
    fs::write(&fake_bin, "#!/bin/sh\n").unwrap();

    // Plant symlinks at the wrapper path and Firefox manifest path pointing to sentinel files.
    let sentinel_wrapper = tmp.path().join("sentinel-wrapper");
    let sentinel_manifest = tmp.path().join("sentinel-manifest");
    fs::write(&sentinel_wrapper, "DO-NOT-OVERWRITE-W").unwrap();
    fs::write(&sentinel_manifest, "DO-NOT-OVERWRITE-M").unwrap();

    fs::create_dir_all(&data_a).unwrap();
    symlink(&sentinel_wrapper, data_a.join(WRAPPER_FILE)).unwrap();

    let ff_dir = home.join(TARGETS[3].rel_dir);
    fs::create_dir_all(&ff_dir).unwrap();
    let ff_manifest = ff_dir.join(MANIFEST_FILE);
    symlink(&sentinel_manifest, &ff_manifest).unwrap();

    let report = install_in(&home, &data_a, &fake_bin, None, None).unwrap();
    assert!(
        !fs::symlink_metadata(&report.wrapper)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(
        !fs::symlink_metadata(&ff_manifest)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(
        fs::read_to_string(&sentinel_wrapper).unwrap(),
        "DO-NOT-OVERWRITE-W"
    );
    assert_eq!(
        fs::read_to_string(&sentinel_manifest).unwrap(),
        "DO-NOT-OVERWRITE-M"
    );

    // Custom ANCLAV_HOME (`data_b`) must NOT claim manifests owned by `data_a`.
    assert!(owned_manifests(&home, &data_b, false).is_empty());
    assert_eq!(owned_manifests(&home, &data_a, false), vec![ff_manifest.clone()]);
    // Platform default includes all installed manifests.
    assert_eq!(owned_manifests(&home, &data_b, true), vec![ff_manifest]);
}

#[test]
fn status_in_reports_none_firefox_only_and_all_installed() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let data = tmp.path().join("data");
    let fake_bin = tmp.path().join("bin/anclav");
    fs::create_dir_all(fake_bin.parent().unwrap()).unwrap();
    fs::write(&fake_bin, "#!/bin/sh\n").unwrap();

    // None installed.
    let empty = core_status(&home, &data);
    assert_eq!(empty.len(), 4);
    assert_eq!(
        empty.iter().map(|s| s.id).collect::<Vec<_>>(),
        vec!["chrome", "brave", "chromium", "firefox"]
    );
    assert_eq!(
        empty.iter().map(|s| s.label).collect::<Vec<_>>(),
        vec!["Google Chrome", "Brave", "Chromium", "Firefox"]
    );
    for s in &empty {
        assert!(!s.installed);
        assert!(!s.valid_wrapper);
        assert!(s.allowed_id.is_none());
    }

    // Firefox-only installed.
    install_in(&home, &data, &fake_bin, None, None).unwrap();
    let ff_only = core_status(&home, &data);
    for s in &ff_only {
        match s.kind {
            BrowserKind::Chrome => {
                assert!(!s.installed);
                assert!(!s.valid_wrapper);
                assert!(s.allowed_id.is_none());
            }
            BrowserKind::Firefox => {
                assert!(s.installed);
                assert!(s.valid_wrapper);
                assert_eq!(s.allowed_id, Some(firefox_addon_id(&data).unwrap()));
            }
        }
    }

    // Chrome + Firefox installed with custom IDs.
    let chrome_id = "abcdefghijklmnopabcdefghijklmnop";
    let custom_ff = "{12345678-1234-1234-1234-1234567890ab}";
    install_in(&home, &data, &fake_bin, Some(chrome_id), Some(custom_ff)).unwrap();
    let all = core_status(&home, &data);
    for s in &all {
        assert!(s.installed, "browser {} should be installed", s.id);
        assert!(s.valid_wrapper, "browser {} wrapper should be valid", s.id);
        match s.kind {
            BrowserKind::Chrome => assert_eq!(s.allowed_id.as_deref(), Some(chrome_id)),
            BrowserKind::Firefox => assert_eq!(s.allowed_id.as_deref(), Some(custom_ff)),
        }
    }
}

#[test]
fn status_in_detects_stale_wrapper_and_handles_malformed_manifest() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let data_a = tmp.path().join("data-a");
    let data_b = tmp.path().join("data-b");
    let fake_bin = tmp.path().join("bin/anclav");
    fs::create_dir_all(fake_bin.parent().unwrap()).unwrap();
    fs::write(&fake_bin, "#!/bin/sh\n").unwrap();

    let chrome_id = "abcdefghijklmnopabcdefghijklmnop";
    let report = install_in(&home, &data_a, &fake_bin, Some(chrome_id), None).unwrap();

    // Checking status against a different data_dir treats the manifest wrapper path as stale.
    let stale_other = core_status(&home, &data_b);
    for s in &stale_other {
        assert!(s.installed);
        assert!(!s.valid_wrapper);
    }

    // Removing execute permission on the wrapper invalidates valid_wrapper.
    fs::set_permissions(&report.wrapper, fs::Permissions::from_mode(0o600)).unwrap();
    let non_exec = core_status(&home, &data_a);
    assert!(non_exec.iter().all(|s| s.installed && !s.valid_wrapper));

    // Restoring execute bit makes it valid again; removing the wrapper invalidates it.
    fs::set_permissions(&report.wrapper, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(core_status(&home, &data_a).iter().all(|s| s.valid_wrapper));
    fs::remove_file(&report.wrapper).unwrap();
    assert!(
        core_status(&home, &data_a)
            .iter()
            .all(|s| s.installed && !s.valid_wrapper)
    );

    // Reinstall, then corrupt Chrome's manifest with malformed JSON -> no panic, invalid wrapper, no allowed_id.
    install_in(&home, &data_a, &fake_bin, Some(chrome_id), None).unwrap();
    let chrome_manifest = home.join(TARGETS[0].rel_dir).join(MANIFEST_FILE);
    fs::write(&chrome_manifest, "{not valid json").unwrap();

    let after_corrupt = core_status(&home, &data_a);
    let chrome = &after_corrupt[0];
    assert_eq!(chrome.id, "chrome");
    assert!(chrome.installed);
    assert!(!chrome.valid_wrapper);
    assert!(chrome.allowed_id.is_none());

    // Sibling valid manifests remain unaffected.
    assert!(after_corrupt[1].valid_wrapper);
    assert_eq!(after_corrupt[1].allowed_id.as_deref(), Some(chrome_id));
    assert!(after_corrupt[3].valid_wrapper);
    assert_eq!(
        after_corrupt[3].allowed_id,
        Some(firefox_addon_id(&data_a).unwrap())
    );
}

#[test]
fn status_in_rejects_oversized_manifest_and_unsafe_wrapper_and_mismatched_host_fields() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let data = tmp.path().join("data");
    let fake_bin = tmp.path().join("bin/anclav");
    fs::create_dir_all(fake_bin.parent().unwrap()).unwrap();
    fs::write(&fake_bin, "#!/bin/sh\n").unwrap();

    let chrome_id = "abcdefghijklmnopabcdefghijklmnop";
    let report = install_in(&home, &data, &fake_bin, Some(chrome_id), None).unwrap();

    // 1. Oversized manifest (> 64 KiB) is rejected without unbounded read.
    let chrome_manifest = home.join(TARGETS[0].rel_dir).join(MANIFEST_FILE);
    let pad = " ".repeat(usize::try_from(status::MAX_MANIFEST_BYTES).unwrap() + 128);
    let huge = format!(
        "{{\"name\":\"{HOST_NAME}\",\"type\":\"stdio\",\"path\":\"{}\",\"allowed_origins\":[\"chrome-extension://{chrome_id}/\"],\"pad\":\"{pad}\"}}",
        report.wrapper.display()
    );
    fs::write(&chrome_manifest, huge).unwrap();
    let after_huge = core_status(&home, &data);
    assert!(after_huge[0].installed);
    assert!(!after_huge[0].valid_wrapper);
    assert!(after_huge[0].allowed_id.is_none());

    // 2. Manifest with mismatched "name" or "type" reports valid_wrapper = false.
    let brave_manifest = home.join(TARGETS[1].rel_dir).join(MANIFEST_FILE);
    fs::write(
        &brave_manifest,
        json!({
            "name": "other.host",
            "type": "stdio",
            "path": report.wrapper.to_str().unwrap(),
            "allowed_origins": [format!("chrome-extension://{chrome_id}/")],
        })
        .to_string(),
    )
    .unwrap();
    let chromium_manifest = home.join(TARGETS[2].rel_dir).join(MANIFEST_FILE);
    fs::write(
        &chromium_manifest,
        json!({
            "name": HOST_NAME,
            "type": "http",
            "path": report.wrapper.to_str().unwrap(),
            "allowed_origins": [format!("chrome-extension://{chrome_id}/")],
        })
        .to_string(),
    )
    .unwrap();
    let after_mismatch = core_status(&home, &data);
    assert!(after_mismatch[1].installed && !after_mismatch[1].valid_wrapper);
    assert!(after_mismatch[2].installed && !after_mismatch[2].valid_wrapper);
    assert!(after_mismatch[3].valid_wrapper);

    // 3. Non-owner-executable (0o601) and world-writable (0o777) wrappers are rejected.
    fs::set_permissions(&report.wrapper, fs::Permissions::from_mode(0o601)).unwrap();
    assert!(!core_status(&home, &data)[3].valid_wrapper);

    fs::set_permissions(&report.wrapper, fs::Permissions::from_mode(0o777)).unwrap();
    assert!(!core_status(&home, &data)[3].valid_wrapper);

    fs::set_permissions(&report.wrapper, fs::Permissions::from_mode(0o750)).unwrap();
    assert!(core_status(&home, &data)[3].valid_wrapper);

    // 4. Symlink wrapper is rejected even when targeting an executable 0o700 file.
    let real_target = tmp.path().join("real-wrapper");
    fs::write(&real_target, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&real_target, fs::Permissions::from_mode(0o700)).unwrap();
    fs::remove_file(&report.wrapper).unwrap();
    symlink(&real_target, &report.wrapper).unwrap();
    assert!(!core_status(&home, &data)[3].valid_wrapper);

    // 5. Directory at wrapper path is rejected.
    fs::remove_file(&report.wrapper).unwrap();
    fs::create_dir(&report.wrapper).unwrap();
    fs::set_permissions(&report.wrapper, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(!core_status(&home, &data)[3].valid_wrapper);
}

#[test]
fn the_wrapper_names_its_command_line_and_is_rewritten_or_removed_only_when_installed() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let home = tmp.path().join("home");
    fs::create_dir_all(&home).unwrap();
    let old_exe = tmp.path().join("it's old/anclav");
    let new_exe = tmp.path().join("new/anclav");
    for exe in [&old_exe, &new_exe] {
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(exe, "bin").unwrap();
    }

    assert_eq!(wrapper_target(&data), None);
    assert!(!rewrite_wrapper(&data, &new_exe).unwrap(), "nothing installed");
    assert!(!data.join(WRAPPER_FILE).exists());

    install_in(&home, &data, &old_exe, None, None).unwrap();
    assert_eq!(wrapper_target(&data), Some(old_exe.canonicalize().unwrap()));
    assert!(rewrite_wrapper(&data, &new_exe).unwrap());
    assert_eq!(wrapper_target(&data), Some(new_exe.canonicalize().unwrap()));
    let mode = fs::metadata(data.join(WRAPPER_FILE))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, WRAPPER_MODE);

    fs::write(data.join(WRAPPER_FILE), "#!/bin/sh\nexec my-own-host\n").unwrap();
    assert_eq!(wrapper_target(&data), None, "not one anclav wrote");
    assert!(remove_wrapper(&data).unwrap());
    assert!(!remove_wrapper(&data).unwrap());
}
