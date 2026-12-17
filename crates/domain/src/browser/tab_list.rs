//! The browser's tab list (ADR 0009, «Its tabs»): a background-only
//! `WebExtension` that tells the machine's agent the open tabs whenever they
//! change, through the browser's native messaging, never on a timer.
//!
//! Like the tab sleeper it has no content scripts, no host permissions and no
//! toolbar: pages see nothing of it. An icon is the one the browser shows for
//! the tab (a `data:` address it already holds), drawn smaller when large,
//! never fetched; a tab without one is sent without.

use super::tabs::ICON_KEY_LEN;

/// Subdirectory under the profile user's home holding the extension.
pub const TAB_LIST_REL_DIR: &str = ".local/share/tab-list";
/// The extension's id.
pub const TAB_LIST_ID: &str = "tab-list@localhost";
/// The native messaging host the extension talks to.
pub const TAB_LIST_HOST: &str = "tab_list";
/// Where that host's program is in the browser's root (the agent's binary,
/// laid in read-only at each start).
pub const TAB_LIST_HOST_PATH: &str = "/run/tab-list";
/// Where the browser looks for the host's description, under the home: the
/// older place and the one of the XDG layout, whichever its version reads.
pub const TAB_LIST_HOST_DIRS: [&str; 2] = [
    ".mozilla/native-messaging-hosts",
    ".config/mozilla/native-messaging-hosts",
];
/// The host's description's file name in those folders.
pub const TAB_LIST_HOST_FILE: &str = "tab_list.json";
/// The files the extension's folder holds.
pub const TAB_LIST_FILES: [&str; 2] = ["manifest.json", "background.js"];

/// Changes closer together than this are told once.
const DEBOUNCE_MS: u32 = 400;
/// A change of titles alone (a chat counting its unread messages) waits this
/// long, so a page that blinks its title costs little.
const TITLE_DEBOUNCE_MS: u32 = 2000;
/// An icon up to this size is sent as the browser has it; a larger one is
/// drawn at [`ICON_PX`] first (kept within `TAB_ICON_MAX`).
const ICON_KEEP: usize = 6 * 1024;
const ICON_PX: u32 = 32;
/// An icon larger than this is not drawn at all: the tab shows none.
const ICON_DRAW_MAX: usize = 256 * 1024;
/// Icons drawn smaller are remembered, by their key, this many at most.
const ICONS_KEPT: usize = 64;

const MANIFEST_JSON: &str = r#"{
  "manifest_version": 2,
  "name": "Tab list",
  "version": "1.0.0",
  "browser_specific_settings": {
    "gecko": {
      "id": "tab-list@localhost"
    }
  },
  "permissions": ["tabs", "nativeMessaging"],
  "background": {
    "scripts": ["background.js"]
  }
}
"#;

/// The extension's Manifest V2 JSON (background-only).
pub const fn tab_list_manifest_json() -> &'static str {
    MANIFEST_JSON
}

/// The native messaging host's description: only this extension may start it.
pub fn tab_list_host_json() -> String {
    format!(
        r#"{{
  "name": "{TAB_LIST_HOST}",
  "description": "Tab list",
  "path": "{TAB_LIST_HOST_PATH}",
  "type": "stdio",
  "allowed_extensions": ["{TAB_LIST_ID}"]
}}
"#
    )
}

/// The extension's `background.js`: on any change to the tabs it waits
/// [`DEBOUNCE_MS`] ([`TITLE_DEBOUNCE_MS`] for titles alone), then sends the
/// list (capped by `max_tabs`, titles and addresses cut, well formed) to the
/// host, each tab's icon by its key (the start of its SHA-256, as
/// `TabIcon::key`) and each picture once a connection. It connects when it
/// first has something to say, and again on the next change if the host
/// went away. A list made while a newer one is being made is never sent.
pub fn tab_list_background_js(max_tabs: usize, title_max: usize, url_max: usize) -> String {
    let head = format!(
        r#""use strict";
const HOST = "{TAB_LIST_HOST}";
const DEBOUNCE_MS = {DEBOUNCE_MS};
const TITLE_DEBOUNCE_MS = {TITLE_DEBOUNCE_MS};
const MAX_TABS = {max_tabs};
const TITLE_MAX = {title_max};
const URL_MAX = {url_max};
const ICON_KEEP = {ICON_KEEP};
const ICON_PX = {ICON_PX};
const ICON_DRAW_MAX = {ICON_DRAW_MAX};
const ICONS_KEPT = {ICONS_KEPT};
const KEY_BYTES = {key_bytes};
"#,
        key_bytes = ICON_KEY_LEN / 2,
    );
    head + BACKGROUND_BODY
}

/// What `background.js` does, after its numbers ([`tab_list_background_js`]).
const BACKGROUND_BODY: &str = r#"const drawn = new Map();
let port = null;
let told = new Set();
let timer = null;
let due = 0;
let made = 0;

function connect() {
  try {
    port = browser.runtime.connectNative(HOST);
    told = new Set();
    port.onDisconnect.addListener(() => { port = null; });
  } catch (_) {
    port = null;
  }
}

function clean(text, max) {
  return String(text || "").slice(0, max).toWellFormed();
}

async function keyOf(text) {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
  return Array.from(new Uint8Array(digest).slice(0, KEY_BYTES), (b) => b.toString(16).padStart(2, "0")).join("");
}

function draw(src) {
  return new Promise((done) => {
    const img = new Image();
    img.onload = () => {
      try {
        const canvas = document.createElement("canvas");
        canvas.width = ICON_PX;
        canvas.height = ICON_PX;
        canvas.getContext("2d").drawImage(img, 0, 0, ICON_PX, ICON_PX);
        done(canvas.toDataURL("image/png"));
      } catch (_) {
        done(null);
      }
    };
    img.onerror = () => done(null);
    img.src = src;
  });
}

async function iconOf(src) {
  if (typeof src !== "string" || !src.startsWith("data:image/") || src.length > ICON_DRAW_MAX) return null;
  const source = await keyOf(src);
  if (drawn.has(source)) return drawn.get(source);
  const data = src.length <= ICON_KEEP ? src : await draw(src);
  const icon = data ? { key: await keyOf(data), data } : null;
  if (drawn.size >= ICONS_KEPT) drawn.delete(drawn.keys().next().value);
  drawn.set(source, icon);
  return icon;
}

async function report() {
  timer = null;
  const mine = ++made;
  const all = await browser.tabs.query({});
  const tabs = [];
  const icons = new Map();
  for (const tab of all.slice(0, MAX_TABS)) {
    const icon = await iconOf(tab.favIconUrl);
    if (icon) icons.set(icon.key, icon.data);
    tabs.push({
      title: clean(tab.title, TITLE_MAX),
      url: clean(tab.url, URL_MAX),
      icon: icon ? icon.key : null,
      active: Boolean(tab.active),
      sleeping: Boolean(tab.discarded),
    });
  }
  if (mine !== made) return;
  if (port === null) connect();
  if (port === null) return;
  const fresh = [...icons].filter(([key]) => !told.has(key)).map(([, data]) => data);
  try {
    port.postMessage({ tabs, icons: fresh, total: all.length });
    told = new Set(icons.keys());
  } catch (_) {
    port = null;
  }
}

function soon(ms) {
  const at = Date.now() + ms;
  if (timer !== null && due <= at) return;
  if (timer !== null) clearTimeout(timer);
  due = at;
  timer = setTimeout(report, ms);
}

function now() {
  soon(DEBOUNCE_MS);
}

for (const event of [
  browser.tabs.onCreated, browser.tabs.onRemoved, browser.tabs.onActivated,
  browser.tabs.onMoved, browser.tabs.onReplaced, browser.tabs.onAttached,
  browser.tabs.onDetached,
]) {
  event.addListener(now);
}
const changed = (_id, info) => soon(Object.keys(info).every((k) => k === "title") ? TITLE_DEBOUNCE_MS : DEBOUNCE_MS);
try {
  browser.tabs.onUpdated.addListener(changed, { properties: ["title", "url", "favIconUrl", "discarded"] });
} catch (_) {
  browser.tabs.onUpdated.addListener(changed);
}
now();
"#;

#[cfg(test)]
#[path = "tab_list_tests.rs"]
mod tests;
