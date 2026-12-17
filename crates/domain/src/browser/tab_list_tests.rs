use super::*;

#[test]
fn the_extension_is_background_only_and_may_talk_to_its_host_only() {
    let val: serde_json::Value = serde_json::from_str(tab_list_manifest_json()).unwrap();
    assert_eq!(val["manifest_version"], 2);
    assert_eq!(val["browser_specific_settings"]["gecko"]["id"], TAB_LIST_ID);
    assert_eq!(val["background"]["scripts"], serde_json::json!(["background.js"]));
    assert_eq!(val["permissions"], serde_json::json!(["tabs", "nativeMessaging"]));
    for forbidden in [
        "content_scripts",
        "browser_action",
        "page_action",
        "host_permissions",
        "web_accessible_resources",
    ] {
        assert!(val.get(forbidden).is_none(), "manifest must omit {forbidden}");
    }
    let host: serde_json::Value = serde_json::from_str(&tab_list_host_json()).unwrap();
    assert_eq!(host["name"], TAB_LIST_HOST);
    assert_eq!(host["path"], TAB_LIST_HOST_PATH);
    assert_eq!(host["type"], "stdio");
    assert_eq!(host["allowed_extensions"], serde_json::json!([TAB_LIST_ID]));
    assert_eq!(TAB_LIST_HOST_FILE, format!("{TAB_LIST_HOST}.json"));
}

#[test]
fn the_list_is_sent_on_changes_only_and_its_icons_are_never_fetched() {
    let js = tab_list_background_js(100, 300, 2048);
    for required in [
        "const MAX_TABS = 100;",
        "const TITLE_MAX = 300;",
        "const URL_MAX = 2048;",
        "browser.runtime.connectNative(HOST)",
        "browser.tabs.onRemoved",
        "browser.tabs.onActivated",
        "browser.tabs.onUpdated.addListener(changed, {",
        "setTimeout(report, ms)",
        "const TITLE_DEBOUNCE_MS = 2000;",
        "k === \"title\") ? TITLE_DEBOUNCE_MS : DEBOUNCE_MS",
        ".toWellFormed()",
        "clean(tab.title, TITLE_MAX)",
        "clean(tab.url, URL_MAX)",
        "crypto.subtle.digest(\"SHA-256\"",
        "const KEY_BYTES = 8;",
        "!told.has(key)",
        "if (mine !== made) return;",
        "src.length > ICON_DRAW_MAX",
        "tab.favIconUrl",
        "tab.discarded",
        "src.startsWith(\"data:image/\")",
        "total: all.length",
        "icons: fresh",
    ] {
        assert!(js.contains(required), "missing `{required}` in background.js");
    }
    for never in [
        "fetch(",
        "setInterval",
        "XMLHttpRequest",
        "alarms",
        "http://",
        "https://",
    ] {
        assert!(!js.contains(never), "`{never}` in background.js");
    }
}

#[test]
fn nothing_the_guest_gets_is_named_after_this_project() {
    let shown = [
        TAB_LIST_REL_DIR.to_owned(),
        TAB_LIST_HOST_PATH.to_owned(),
        TAB_LIST_HOST_DIRS.join(" "),
        tab_list_manifest_json().to_owned(),
        tab_list_host_json(),
        tab_list_background_js(100, 300, 2048),
    ];
    for text in shown {
        let lower = text.to_lowercase();
        for name in ["anclav", "nclave"] {
            assert!(!lower.contains(name), "{name} in {text}");
        }
    }
}
