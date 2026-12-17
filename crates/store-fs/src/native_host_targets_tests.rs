use std::collections::BTreeSet;
use std::path::Path;

use super::*;
use crate::native_host::{BROWSER_APPS, browser_app, browser_of_exe};

#[test]
fn the_tables_hold_together() {
    let ids: BTreeSet<_> = TARGETS.iter().map(|t| t.id).collect();
    assert_eq!(ids.len(), TARGETS.len(), "unique targets");
    let apps: BTreeSet<_> = BROWSER_APPS.iter().map(|a| a.id).collect();
    assert_eq!(apps.len(), BROWSER_APPS.len(), "unique browsers");
    for t in TARGETS {
        assert!(
            BROWSER_APPS.iter().any(|a| a.target() == Some(t)),
            "{} has a browser",
            t.id
        );
        assert!(t.rel_dir.ends_with("NativeMessagingHosts") || t.rel_dir.ends_with("native-messaging-hosts"));
    }
    let always: Vec<_> = TARGETS.iter().filter(|t| t.always).map(|t| t.id).collect();
    assert_eq!(always, ["chrome", "brave", "chromium", "firefox"]);
    for a in BROWSER_APPS.iter().filter(|a| a.target().is_some()) {
        let firefox = a.target().is_some_and(|t| t.kind == BrowserKind::Firefox);
        assert_eq!(firefox, a.page.starts_with("about:"), "{}", a.id);
    }
    assert!(browser_app("chrome").is_some());
    assert!(browser_app("edge-dev").is_none());
    // No browser made in Russia is supported.
    for app in BROWSER_APPS {
        let name = format!("{} {} {:?}", app.id, app.label, app.mac_bundles).to_lowercase();
        for banned in ["yandex", "yabrowser", "atom", "sputnik", "amigo", "mail.ru"] {
            assert!(!name.contains(banned), "{name}");
        }
    }
}

#[test]
fn the_native_hosts_parent_tells_the_browser() {
    let cases: &[(&str, Option<&str>)] = if cfg!(target_os = "macos") {
        &[
            (
                "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
                Some("chrome"),
            ),
            (
                "/Applications/Google Chrome Beta.app/Contents/MacOS/Google Chrome Beta",
                Some("chrome-beta"),
            ),
            (
                "/Users/al/Applications/Opera GX.app/Contents/MacOS/Opera",
                Some("opera-gx"),
            ),
            (
                "/Applications/Firefox Developer Edition.app/Contents/MacOS/firefox",
                Some("firefox-dev"),
            ),
            ("/Applications/Zen.app/Contents/MacOS/zen", Some("zen")),
            ("/Applications/Safari.app/Contents/MacOS/Safari", None),
        ]
    } else {
        &[
            ("/opt/google/chrome/chrome", Some("chrome")),
            ("/opt/google/chrome-beta/chrome", Some("chrome-beta")),
            ("/usr/lib/chromium/chromium", Some("chromium")),
            ("/opt/chromium.org/thorium/thorium", Some("thorium")),
            ("/opt/microsoft/msedge/msedge", Some("edge")),
            ("/opt/firefox-developer-edition/firefox", Some("firefox-dev")),
            ("/snap/firefox/5000/usr/lib/firefox/firefox", Some("firefox")),
            ("/home/zenon/bin/epiphany", None),
        ]
    };
    for (path, want) in cases {
        assert_eq!(browser_of_exe(Path::new(path)).map(|a| a.id), *want, "{path}");
    }
}

#[test]
fn a_browsers_folder_is_written_only_when_it_is_here_or_asked_for() {
    let tmp = tempfile::tempdir().unwrap();
    let (home, data) = (tmp.path().join("home"), tmp.path().join("data"));
    let exe = tmp.path().join("anclav");
    std::fs::write(&exe, "#!/bin/sh\n").unwrap();
    let ids = (Some(crate::native_host::DEFAULT_CHROME_ID), None);
    let written = |report: &crate::native_host::InstallReport| -> BTreeSet<&'static str> {
        TARGETS
            .iter()
            .filter(|t| {
                report
                    .manifests
                    .contains(&home.join(t.rel_dir).join(crate::native_host::MANIFEST_FILE))
            })
            .map(|t| t.id)
            .collect()
    };
    let first = crate::native_host::install_for(&home, &data, &exe, ids, &[]).unwrap();
    assert_eq!(
        written(&first),
        BTreeSet::from(["chrome", "brave", "chromium", "firefox"])
    );

    let vivaldi = TARGETS.iter().find(|t| t.id == "vivaldi").unwrap();
    std::fs::create_dir_all(home.join(vivaldi.rel_dir).parent().unwrap()).unwrap();
    let again = crate::native_host::install_for(&home, &data, &exe, ids, &["edge"]).unwrap();
    let got = written(&again);
    assert!(got.contains("vivaldi"), "its data folder is here: {got:?}");
    assert!(got.contains("edge"), "the app found it installed: {got:?}");
    assert!(!got.contains("thorium"), "{got:?}");
}
