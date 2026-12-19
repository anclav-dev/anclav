use std::fs;
use std::path::Path;

use super::*;

#[test]
fn macos_plist_round_trip_and_xml_escaping() {
    let dir = tempfile::tempdir().unwrap();
    let exe = Path::new("/Applications/anclav & <dev> \"1\" 'test'.app/Contents/MacOS/anclav");
    assert!(!macos_is_enabled_in(dir.path()));

    macos_set_enabled_in(dir.path(), exe, true).unwrap();
    assert!(macos_is_enabled_in(dir.path()));
    let text = fs::read_to_string(macos_plist_path(dir.path())).unwrap();
    assert!(text.contains("<string>app.anclav.desktop</string>"));
    assert!(text.contains("<true/>"));
    assert!(text.contains(
        "/Applications/anclav &amp; &lt;dev&gt; &quot;1&quot; &apos;test&apos;.app/Contents/MacOS/anclav"
    ));

    // A plist explicitly marked Disabled reads as disabled.
    fs::write(
        macos_plist_path(dir.path()),
        "<plist><dict><key>Disabled</key>\n<true/></dict></plist>",
    )
    .unwrap();
    assert!(!macos_is_enabled_in(dir.path()));

    macos_set_enabled_in(dir.path(), exe, false).unwrap();
    assert!(!macos_is_enabled_in(dir.path()));
    // Disabling again when already absent is a no-op.
    macos_set_enabled_in(dir.path(), exe, false).unwrap();
}

#[test]
fn linux_desktop_entry_round_trip_and_double_backslash_exec_escaping() {
    let dir = tempfile::tempdir().unwrap();
    let exe = Path::new(r#"/opt/anclav $100%\a/bin/anclav "dev" `x`"#);
    assert!(!linux_is_enabled_in(dir.path()));

    linux_set_enabled_in(dir.path(), exe, true).unwrap();
    assert!(linux_is_enabled_in(dir.path()));
    let text = fs::read_to_string(linux_desktop_path(dir.path())).unwrap();
    assert!(text.contains("Name=anclav"));
    assert!(text.contains("X-GNOME-Autostart-enabled=true"));
    assert!(
        text.contains(r#"Exec="/opt/anclav \\$100%%\\\\a/bin/anclav \\"dev\\" \\`x\\`""#),
        "unexpected Exec line in:\n{text}"
    );

    // Hidden or explicitly disabled entries read as disabled.
    fs::write(
        linux_desktop_path(dir.path()),
        "[Desktop Entry]\nType=Application\nX-GNOME-Autostart-enabled=false\n",
    )
    .unwrap();
    assert!(!linux_is_enabled_in(dir.path()));

    linux_set_enabled_in(dir.path(), exe, false).unwrap();
    assert!(!linux_is_enabled_in(dir.path()));
}

#[test]
fn control_characters_in_executable_path_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    for bad in [
        "/opt/anclav\nExec=/bin/sh",
        "/opt/anclav\r/bin/anclav",
        "/opt/anclav\t/bin/anclav",
        "",
    ] {
        let exe = Path::new(bad);
        assert!(macos_set_enabled_in(dir.path(), exe, true).is_err(), "{bad:?}");
        assert!(linux_set_enabled_in(dir.path(), exe, true).is_err(), "{bad:?}");
    }
}

#[test]
fn symlink_intermediate_and_leaf_directories_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let exe = Path::new("/Applications/anclav.app/Contents/MacOS/anclav");

    // Intermediate symlink: ~/Library -> outside
    std::os::unix::fs::symlink(outside.path(), dir.path().join("Library")).unwrap();
    assert!(macos_set_enabled_in(dir.path(), exe, true).is_err());
    assert!(macos_set_enabled_in(dir.path(), exe, false).is_err());
    assert!(!macos_is_enabled_in(dir.path()));

    // Leaf directory symlink: ~/Library/LaunchAgents -> outside
    let dir2 = tempfile::tempdir().unwrap();
    let lib = dir2.path().join("Library");
    fs::create_dir_all(&lib).unwrap();
    std::os::unix::fs::symlink(outside.path(), lib.join("LaunchAgents")).unwrap();
    assert!(macos_set_enabled_in(dir2.path(), exe, true).is_err());
    assert!(macos_set_enabled_in(dir2.path(), exe, false).is_err());
    assert!(!macos_is_enabled_in(dir2.path()));

    // Linux autostart directory symlink: ~/.config/autostart -> outside
    let cfg = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), cfg.path().join("autostart")).unwrap();
    assert!(linux_set_enabled_in(cfg.path(), exe, true).is_err());
    assert!(linux_set_enabled_in(cfg.path(), exe, false).is_err());
    assert!(!linux_is_enabled_in(cfg.path()));
}

#[test]
fn linux_creates_missing_xdg_config_home() {
    let dir = tempfile::tempdir().unwrap();
    let missing_cfg = dir.path().join("missing-xdg");
    let exe = Path::new("/opt/anclav/bin/anclav");
    linux_set_enabled_in(&missing_cfg, exe, true).unwrap();
    assert!(linux_is_enabled_in(&missing_cfg));
}
