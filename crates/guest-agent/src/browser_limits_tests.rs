use anclav_domain::{BROWSER_ADDONS_DIR, BROWSER_DATA_DIR, TAB_SLEEPER_REL_DIR};

use super::*;
use crate::browser_plan::PROFILE_SUBDIR;

#[test]
fn a_normal_start_sees_the_whole_home_and_an_agents_its_own_folders_only() {
    let places = browser_places!();
    let (normal, limited) = places.split_once("\nelse\n").unwrap();
    // As before agent control existed: nothing of the home or /tmp is hidden or lost.
    assert!(normal.contains(r#"if [ -z "$limits" ]; then"#));
    assert!(normal.contains(r#"for d in tmp home; do mount --rbind "/$d" "$root/$d"; done"#));
    // An agent's: its own /tmp and /dev/shm, never the machine's, with the
    // display's socket folder laid in.
    assert!(!limited.contains("--rbind"));
    assert!(limited.contains(r#"mount -t tmpfs -o mode=1777,nosuid,nodev tmpfs "$root/tmp""#));
    assert!(limited.contains(r#"tmpfs "$root/dev/shm""#));
    assert!(limited.contains(&format!(r#"mount --bind {X11_DIR} "$root/tmp/.X11-unix""#)));
    assert_eq!(Path::new(X11_SOCKET).parent(), Some(Path::new(X11_DIR)));
    for kept in [
        BROWSER_DATA_DIR,
        BROWSER_ADDONS_DIR,
        TAB_SLEEPER_REL_DIR,
        PROFILE_SUBDIR,
        FONT_CACHE_DIR,
        "Downloads",
    ] {
        assert!(limited.contains(&format!("\"$home/{kept}\"")), "{kept}");
    }
    // Never the person's other entries, never through a link.
    assert!(!limited.contains(r#""$home"/*"#));
    assert!(limited.contains(r#"[ ! -L "$p" ]"#));
    assert!(limited.contains(r"lowerdir=$limits:$root/opt/browser"));
}

#[test]
fn an_agents_browser_runs_in_its_own_pid_namespace_and_is_entered_so() {
    let normal = unshare_args(false);
    assert!(!normal.contains(&"--pid") && !normal.contains(&"--fork"));
    let limited = unshare_args(true);
    for want in ["--mount", "--pid", "--fork", "--kill-child"] {
        assert!(limited.contains(&want), "{want}");
    }
    assert_eq!(
        enter_args(7, true),
        [
            "nsenter", "--target", "7", "--mount", "--pid", "--root", "--wd", "--"
        ]
    );
    assert!(!enter_args(7, false).contains(&"--pid".to_owned()));
}

#[test]
fn the_addon_folders_are_read_only_for_an_agents_browser() {
    let places = browser_places!();
    let limited = places.split_once("\nelse\n").unwrap().1;
    let (writable, read_only) = limited.split_once("ro=1").unwrap();
    for folder in [BROWSER_ADDONS_DIR, TAB_SLEEPER_REL_DIR] {
        assert!(read_only.contains(&format!("\"$home/{folder}\"")), "{folder}");
        assert!(!writable.contains(&format!("\"$home/{folder}\"")), "{folder}");
    }
    assert!(limited.contains(r#"if [ -n "$ro" ]; then mount -o remount,ro,bind "$root$p"; fi"#));
}

#[test]
fn an_agents_start_gets_the_policies_and_the_check_page_still_opens() {
    let ids = [
        "ublock0@raymondhill.net".to_owned(),
        "tab-sleeper@localhost".to_owned(),
    ];
    let text = policies(&ids);
    let policies: Value = serde_json::from_str(&text).unwrap();
    let p = &policies["policies"];
    for blocked in [
        "BlockAboutAddons",
        "BlockAboutConfig",
        "BlockAboutProfiles",
        "BlockAboutSupport",
        "DisableDeveloperTools",
    ] {
        assert_eq!(p[blocked], true, "{blocked}");
    }
    assert_eq!(p["PasswordManagerEnabled"], false);
    assert_eq!(p["WebsiteFilter"]["Block"][0], "file:///*");
    assert_eq!(p["WebsiteFilter"]["Exceptions"][0], CHECK_URL);
    // No add-on install but the persona's own ones.
    assert_eq!(p["InstallAddonsPermission"]["Default"], false);
    let extensions = p["ExtensionSettings"].as_object().unwrap();
    assert_eq!(extensions["*"]["installation_mode"], "blocked");
    for id in &ids {
        assert_eq!(extensions[id]["installation_mode"], "allowed", "{id}");
    }
    assert_eq!(extensions.len(), 3);

    let dir = tempfile::tempdir().unwrap();
    write_under(dir.path(), &text).unwrap();
    let file = dir.path().join("distribution/policies.json");
    assert_eq!(fs::read_to_string(&file).unwrap(), text);
    assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o644);
    assert_eq!(prepare(false, &ids).unwrap(), None);

    let x11 = dir.path().join("x11");
    fs::create_dir(&x11).unwrap();
    fs::write(x11.join("X1"), "").unwrap();
    display_folder(&x11).unwrap();
    assert_eq!(fs::metadata(&x11).unwrap().permissions().mode() & 0o7777, 0o1777);
    assert!(!x11.join("X1").exists(), "an earlier start's socket is gone");
}

#[test]
fn the_allowed_addons_are_the_ones_the_persona_loads_by_their_own_ids() {
    let config = r#"{"addons": ["/opt/browser/addons/UBO", "/home/u/.local/share/browser-addons/x",
        "/home/u/.local/share/browser-addons/no-id", "/home/u/.local/share/browser-addons/star",
        "/home/u/.local/share/browser-addons/again"]}"#;
    let read = |path: &str| -> Option<Vec<u8>> {
        let manifest =
            |id: &str| format!(r#"{{"browser_specific_settings": {{"gecko": {{"id": "{id}"}}}}}}"#);
        let text = match path {
            "/opt/browser/addons/UBO/manifest.json" => manifest("uBlock0@raymondhill.net"),
            "/home/u/.local/share/browser-addons/x/manifest.json" => manifest("x@example.org"),
            "/home/u/.local/share/browser-addons/no-id/manifest.json" => r#"{"name": "n"}"#.to_owned(),
            "/home/u/.local/share/browser-addons/star/manifest.json" => manifest("*"),
            "/home/u/.local/share/browser-addons/again/manifest.json" => manifest("again@example.org"),
            _ => return None,
        };
        Some(text.into_bytes())
    };
    assert_eq!(
        addon_ids(config, read),
        ["uBlock0@raymondhill.net", "x@example.org", "again@example.org"]
    );
    let twice = r#"{"addons": ["/opt/browser/addons/UBO", "/opt/browser/addons/UBO"]}"#;
    assert_eq!(addon_ids(twice, read), ["uBlock0@raymondhill.net"]);
    assert!(addon_ids("not json", read).is_empty());
    assert!(addon_ids("{}", read).is_empty());
}
