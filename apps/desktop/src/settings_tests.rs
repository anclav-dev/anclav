use std::fs;
use std::path::PathBuf;

use anclav_domain::{IMAGE_BROWSER_LAYER, IMAGE_FILES, IMAGE_MANIFEST};
use anclav_store_fs::{ImageManifest, Layout, ProgramDirs, Vault};

use super::*;

fn import_image_with_browser(core: &Core, built_at: &str, browser_version: &str) {
    let dir = tempfile::tempdir().unwrap();
    for f in IMAGE_FILES {
        fs::write(dir.path().join(f), f).unwrap();
    }
    fs::write(dir.path().join(IMAGE_BROWSER_LAYER), "browser").unwrap();
    let manifest = ImageManifest {
        os: "Debian".into(),
        kernel_release: "6.12.48".into(),
        kernel_format: "raw".into(),
        root_partition: 1,
        base_fs_uuid: "u1".into(),
        base_part_uuid: "u2".into(),
        built_at: built_at.into(),
        packages: 10,
        guest_protocol: Some(core.runtime.guest_protocol()),
        browser_version: Some(browser_version.into()),
    };
    fs::write(
        dir.path().join(IMAGE_MANIFEST),
        serde_json::to_vec(&manifest).unwrap(),
    )
    .unwrap();
    core.images.import(dir.path()).unwrap();
}

fn install_override(layout: &Layout, tag: &str) {
    let staged = anclav_store_fs::browser_override_staging_zip(layout).unwrap();
    let bytes = b"PK\x03\x04camoufox-test-archive";
    fs::write(&staged, bytes).unwrap();
    anclav_store_fs::install_browser_override(layout, &staged, tag, &"a".repeat(64), bytes.len() as u64)
        .unwrap();
}

#[test]
fn older_override_never_shadows_newer_image_and_prune_removes_stale_overrides() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let vault = Vault::for_tests(&layout, ProgramDirs::only(Vec::new()));
    let core = Core::new(layout.clone(), vault, PathBuf::new(), PathBuf::new());

    import_image_with_browser(&core, "2026-12-12T03:00:00Z", "v159.0-beta.45");
    install_override(&layout, "v159.0-beta.44");

    // Older override must never shadow the newer image in settings::view.
    let shown = view(&core).unwrap();
    assert_eq!(shown.current_browser_version, "v159.0-beta.45");
    assert_eq!(shown.image.unwrap().browser_version, "v159.0-beta.45");

    // Pruning removes the stale older override.
    prune_stale_browser_override(&core);
    assert_eq!(
        anclav_store_fs::installed_browser_override(&layout).unwrap(),
        None
    );

    // Equal override is also pruned.
    install_override(&layout, "v159.0-beta.45");
    prune_stale_browser_override(&core);
    assert_eq!(
        anclav_store_fs::installed_browser_override(&layout).unwrap(),
        None
    );

    // Strictly newer override IS active and is preserved by prune.
    install_override(&layout, "v159.0-beta.46");
    let shown = view(&core).unwrap();
    assert_eq!(shown.current_browser_version, "v159.0-beta.46");
    assert_eq!(shown.image.unwrap().browser_version, "v159.0-beta.46");
    prune_stale_browser_override(&core);
    assert_eq!(
        anclav_store_fs::installed_browser_override(&layout)
            .unwrap()
            .map(|o| o.tag),
        Some("v159.0-beta.46".into())
    );
}

#[test]
fn mcp_settings_defaults_off_and_reports_cli_path() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let vault = Vault::for_tests(&layout, ProgramDirs::only(Vec::new()));
    let cli = PathBuf::from("/Applications/anclav.app/Contents/MacOS/anclav");
    let core = Core::new(layout, vault, PathBuf::new(), cli);

    let before = view(&core).unwrap();
    assert!(!before.mcp_enabled);
    assert_eq!(
        before.mcp_cli_path,
        "/Applications/anclav.app/Contents/MacOS/anclav"
    );

    core.settings.update(|s| s.mcp_enabled = true).unwrap();
    let after = view(&core).unwrap();
    assert!(after.mcp_enabled);
    assert_eq!(after.ssh.temporary_place, None);

    let dir2 = tempfile::tempdir().unwrap();
    let layout2 = Layout::new(dir2.path());
    let vault2 = Vault::for_tests(&layout2, ProgramDirs::only(Vec::new()));
    let translocated = PathBuf::from(
        "/private/var/folders/xx/yy/T/AppTranslocation/12345/d/anclav.app/Contents/MacOS/anclav",
    );
    let core2 = Core::new(layout2, vault2, PathBuf::new(), translocated);
    assert_eq!(view(&core2).unwrap().ssh.temporary_place, Some("appTranslocated"));
}

#[test]
fn log_file_mib_and_auto_update_flags_surface_in_settings_view() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let vault = Vault::for_tests(&layout, ProgramDirs::only(Vec::new()));
    let core = Core::new(layout, vault, PathBuf::new(), PathBuf::new());

    let before = view(&core).unwrap();
    assert_eq!(before.privacy.file_mib, anclav_store_fs::DEFAULT_LOG_FILE_MIB);
    assert!(!before.auto_update_images);
    assert!(!before.auto_update_server_parts);

    core.settings
        .update(|s| {
            s.connection_log_file_mib = 50;
            s.auto_update_images = true;
            s.auto_update_server_parts = true;
        })
        .unwrap();
    let after = view(&core).unwrap();
    assert_eq!(after.privacy.file_mib, 50);
    assert!(after.auto_update_images);
    assert!(after.auto_update_server_parts);

    // Out-of-range persisted values are normalized into MIN..=MAX.
    core.settings.update(|s| s.connection_log_file_mib = 999).unwrap();
    assert_eq!(
        view(&core).unwrap().privacy.file_mib,
        anclav_store_fs::MAX_LOG_FILE_MIB
    );
    core.settings.update(|s| s.connection_log_file_mib = 0).unwrap();
    assert_eq!(
        view(&core).unwrap().privacy.file_mib,
        anclav_store_fs::MIN_LOG_FILE_MIB
    );
}

#[test]
fn tool_ask_alert_defaults_to_notify_and_surfaces_in_settings_view() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let vault = Vault::for_tests(&layout, ProgramDirs::only(Vec::new()));
    let core = Core::new(layout, vault, PathBuf::new(), PathBuf::new());

    let before = view(&core).unwrap();
    assert_eq!(before.tool_ask_alert, anclav_store_fs::ToolAskAlert::Notify);
    let json = serde_json::to_value(&before).unwrap();
    assert_eq!(json["toolAskAlert"], "notify");

    for (mode, expected) in [
        (anclav_store_fs::ToolAskAlert::Focus, "focus"),
        (anclav_store_fs::ToolAskAlert::Both, "both"),
        (anclav_store_fs::ToolAskAlert::Notify, "notify"),
    ] {
        core.settings.update(|s| s.tool_ask_alert = mode).unwrap();
        let after = view(&core).unwrap();
        assert_eq!(after.tool_ask_alert, mode);
        assert_eq!(serde_json::to_value(&after).unwrap()["toolAskAlert"], expected);
    }
}

#[test]
fn ssh_no_autostart_defaults_false_and_surfaces_in_settings_view() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let vault = Vault::for_tests(&layout, ProgramDirs::only(Vec::new()));
    let core = Core::new(layout, vault, PathBuf::new(), PathBuf::new());

    let before = view(&core).unwrap();
    assert!(!before.ssh.no_autostart);
    assert_eq!(serde_json::to_value(&before).unwrap()["ssh"]["noAutostart"], false);

    core.settings.update(|s| s.ssh_no_autostart = true).unwrap();
    let after = view(&core).unwrap();
    assert!(after.ssh.no_autostart);
    assert_eq!(serde_json::to_value(&after).unwrap()["ssh"]["noAutostart"], true);
}
