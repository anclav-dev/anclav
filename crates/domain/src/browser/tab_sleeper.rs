//! Built-in `anclav-tab-sleeper` `WebExtension` and Chrome Memory Saver-style
//! browser chrome CSS for discarding inactive background tabs (ADR 0033).
//!
//! Strictly background-only (`permissions: ["tabs", "alarms"]`): zero
//! `content_scripts`, zero host/network permissions, and zero toolbar UI so
//! web pages observe no injected DOM, scripts, or extension fingerprint.

/// Subdirectory under the profile user's home holding the generated extension.
pub const TAB_SLEEPER_REL_DIR: &str = ".local/share/anclav/tab-sleeper";

/// Firefox `user.js` preference enabling `chrome/userChrome.css` for discarded-tab styling.
pub const TAB_SLEEPER_USER_CHROME_PREF: &str =
    "user_pref(\"toolkit.legacyUserProfileCustomizations.stylesheets\", true);\n";

/// Pure browser chrome CSS (zero page mutation) giving discarded tabs a dimmed
/// grayscale favicon with a subtle dashed ring and dimmed tab label.
pub const DISCARDED_TAB_USER_CHROME_CSS: &str = r#"/* Chrome Memory Saver cue for discarded background tabs */
.tabbrowser-tab[pending="true"] .tab-icon-image {
  opacity: 0.45 !important;
  filter: grayscale(70%) !important;
  outline: 1.5px dashed rgba(255, 255, 255, 0.48) !important;
  outline-offset: 2px !important;
  border-radius: 50% !important;
}

.tabbrowser-tab[pending="true"] .tab-label {
  opacity: 0.56 !important;
}
"#;

const MANIFEST_JSON: &str = r#"{
  "manifest_version": 2,
  "name": "anclav tab sleeper",
  "version": "1.0.0",
  "browser_specific_settings": {
    "gecko": {
      "id": "tab-sleeper@anclav.local"
    }
  },
  "permissions": ["tabs", "alarms"],
  "background": {
    "scripts": ["background.js"]
  }
}
"#;

/// Returns the Manifest V2 JSON for `anclav-tab-sleeper` (background-only).
pub const fn tab_sleeper_manifest_json() -> &'static str {
    MANIFEST_JSON
}

/// Generates `background.js` that discards eligible background tabs inactive
/// for at least `discard_minutes` via native `browser.tabs.discard()`.
pub fn tab_sleeper_background_js(discard_minutes: u32) -> String {
    format!(
        r#""use strict";
const DISCARD_MS = {discard_minutes} * 60 * 1000;
const ALARM_NAME = "anclav-tab-sleeper-sweep";
const INTERNAL = ["about:", "moz-extension:", "chrome:", "resource:"];
const lastActive = new Map();

function mark(id) {{
  if (id !== undefined) lastActive.set(id, Date.now());
}}

function isInternalUrl(url) {{
  if (typeof url !== "string" || !url) return true;
  if (INTERNAL.some((p) => url.startsWith(p))) return true;
  return !(url.startsWith("http://") || url.startsWith("https://"));
}}

function isEligible(tab) {{
  if (!tab || tab.id === undefined) return false;
  if (tab.active || tab.pinned || tab.audible || tab.discarded) return false;
  const s = tab.sharingState;
  if (s && (s.camera || s.microphone || s.screen)) return false;
  return !isInternalUrl(tab.url);
}}

browser.tabs.onActivated.addListener((info) => {{
  mark(info.tabId);
  if (info.previousTabId != null) mark(info.previousTabId);
}});
browser.tabs.onRemoved.addListener((id) => lastActive.delete(id));
browser.tabs.onUpdated.addListener((id, info, tab) => {{
  if ((tab && (tab.active || tab.audible)) || info.audible || info.url) mark(id);
}});

async function sweep() {{
  if (DISCARD_MS <= 0) return;
  const now = Date.now();
  for (const tab of await browser.tabs.query({{}})) {{
    if (tab.id === undefined) continue;
    if (tab.active || tab.audible || !lastActive.has(tab.id)) {{
      lastActive.set(tab.id, now);
      continue;
    }}
    if (isEligible(tab) && now - lastActive.get(tab.id) >= DISCARD_MS) {{
      try {{ await browser.tabs.discard(tab.id); }} catch (_) {{}}
    }}
  }}
}}

async function init() {{
  const now = Date.now();
  for (const tab of await browser.tabs.query({{}})) {{
    if (tab.id !== undefined) lastActive.set(tab.id, now);
  }}
  browser.alarms.create(ALARM_NAME, {{ periodInMinutes: 1 }});
}}

browser.alarms.onAlarm.addListener((alarm) => {{
  if (alarm.name === ALARM_NAME) sweep();
}});
init();
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_is_valid_mv2_background_only_without_host_or_content_scripts() {
        let val: serde_json::Value = serde_json::from_str(tab_sleeper_manifest_json()).unwrap();
        assert_eq!(val["manifest_version"], 2);
        assert_eq!(val["name"], "anclav tab sleeper");
        assert_eq!(val["version"], "1.0.0");
        assert_eq!(
            val["browser_specific_settings"]["gecko"]["id"],
            "tab-sleeper@anclav.local"
        );
        assert_eq!(val["background"]["scripts"], serde_json::json!(["background.js"]));
        assert_eq!(val["permissions"], serde_json::json!(["tabs", "alarms"]));
        for forbidden in [
            "content_scripts",
            "browser_action",
            "page_action",
            "host_permissions",
        ] {
            assert!(val.get(forbidden).is_none(), "manifest must omit {forbidden}");
        }
        let raw = tab_sleeper_manifest_json();
        assert!(!raw.contains("<all_urls>") && !raw.contains("http://") && !raw.contains("https://"));
    }

    #[test]
    fn background_js_skips_protected_tabs_and_internal_urls() {
        let js = tab_sleeper_background_js(15);
        for required in [
            "const DISCARD_MS = 15 * 60 * 1000;",
            "browser.alarms.create",
            "browser.tabs.onActivated",
            "if (info.previousTabId != null) mark(info.previousTabId);",
            "browser.tabs.onUpdated",
            "browser.tabs.onRemoved",
            "browser.tabs.discard(tab.id)",
            "tab.active",
            "tab.pinned",
            "tab.audible",
            "tab.discarded",
            "tab.sharingState",
            "s.camera",
            "s.microphone",
            "s.screen",
            "\"about:\"",
            "\"moz-extension:\"",
            "\"chrome:\"",
            "\"resource:\"",
            "http://",
            "https://",
        ] {
            assert!(js.contains(required), "missing `{required}` in background.js");
        }
    }

    #[test]
    fn user_chrome_css_and_pref_target_pending_tabs() {
        assert!(DISCARDED_TAB_USER_CHROME_CSS.contains(r#".tabbrowser-tab[pending="true"]"#));
        assert!(DISCARDED_TAB_USER_CHROME_CSS.contains(".tab-label"));
        assert!(DISCARDED_TAB_USER_CHROME_CSS.contains("grayscale(70%)"));
        assert!(DISCARDED_TAB_USER_CHROME_CSS.contains("dashed"));
        assert_eq!(
            TAB_SLEEPER_USER_CHROME_PREF,
            "user_pref(\"toolkit.legacyUserProfileCustomizations.stylesheets\", true);\n"
        );
        assert_eq!(TAB_SLEEPER_REL_DIR, ".local/share/anclav/tab-sleeper");
    }
}
