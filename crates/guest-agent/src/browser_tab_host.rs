//! The browser's tab list (ADR 0009, «Its tabs»), the parts outside the
//! agent's channel: the extension's files and the native messaging host's
//! description in the home, the extension added to what the browser loads,
//! and the host itself, which the browser starts and which only carries what
//! the extension says to the agent's socket.
//!
//! The browser runs the agent's own binary as that host, laid read-only into
//! its root at [`TAB_LIST_HOST_PATH`] by the start script ([`tab_host`]);
//! the socket is in the screen's folder, which only the user and root reach.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "used by the Linux-only modules")
)]

use std::borrow::Cow;
use std::io::{ErrorKind, Read};
use std::path::Path;

use anclav_domain::{
    TAB_LIST_HOST_DIRS, TAB_LIST_HOST_FILE, TAB_LIST_HOST_PATH, TAB_LIST_REL_DIR, TAB_TITLE_MAX, TAB_URL_MAX,
    TABS_MAX, tab_list_background_js, tab_list_host_json, tab_list_manifest_json,
};
use anyhow::{Context, Result, bail};
use serde_json::Value;

use crate::browser_profile::write_in_home;

/// Where the agent hears the tab list, in the screen's folder.
pub const TABS_SOCKET: &str = "/run/browser/view/tabs";
/// The same as the browser's root sees it.
pub const TABS_SOCKET_SEEN: &str = "/run/view/tabs";
/// One message of the extension is far smaller than this (a hundred tabs with
/// their small icons); a larger one ends the connection.
pub const FRAME_MAX: usize = 2 << 20;

/// Lays the agent's binary (`$tabhost`, none: no tab list) into the
/// browser's root as the native messaging host: read-only, and only that file.
macro_rules! tab_host {
    () => {
        r#"if [ -n "$tabhost" ]; then
  : > "$root/run/tab-list"
  mount --bind "$tabhost" "$root/run/tab-list"
  mount -o remount,ro,bind,nosuid,nodev "$root/run/tab-list"
fi
"#
    };
}
pub(crate) use tab_host;

/// Whether the agent runs as the tab list's host (`argv[0]`).
pub fn is_host(name: &str) -> bool {
    name == TAB_LIST_HOST_PATH
}

/// The native messaging host: what the browser writes to it goes to the
/// agent's socket as it is, until either side ends. The agent reads it.
pub fn serve_host() -> Result<()> {
    let mut socket = std::os::unix::net::UnixStream::connect(TABS_SOCKET_SEEN).context("reach the agent")?;
    let mut input = std::io::stdin().lock();
    match std::io::copy(&mut input, &mut socket) {
        Err(e) if e.kind() != ErrorKind::BrokenPipe => Err(e.into()),
        _ => Ok(()),
    }
}

/// Writes the extension and the host's description into `home`, owned by
/// the user, before a start.
pub fn prepare_files(home: &Path, uid: u32, gid: u32) -> Result<()> {
    let background = tab_list_background_js(TABS_MAX, TAB_TITLE_MAX, TAB_URL_MAX);
    let extension = [
        ("manifest.json", tab_list_manifest_json()),
        ("background.js", background.as_str()),
    ];
    write_in_home(home, TAB_LIST_REL_DIR, &extension, uid, gid)?;
    let host = tab_list_host_json();
    for dir in TAB_LIST_HOST_DIRS {
        write_in_home(home, dir, &[(TAB_LIST_HOST_FILE, host.as_str())], uid, gid)?;
    }
    Ok(())
}

/// The browser's configuration (`CAMOU_CONFIG`) with the tab list among the
/// add-ons it loads; one that does not read as an object stays as it is.
pub fn with_tab_list(config: &str, home: &str) -> String {
    let Ok(Value::Object(mut map)) = serde_json::from_str::<Value>(config) else {
        return config.to_owned();
    };
    let dir = Value::String(format!("{}/{TAB_LIST_REL_DIR}", home.trim_end_matches('/')));
    let addons = map.entry("addons").or_insert_with(|| Value::Array(Vec::new()));
    let Value::Array(list) = addons else {
        return config.to_owned();
    };
    if !list.contains(&dir) {
        list.push(dir);
    }
    Value::Object(map).to_string()
}

/// `json` with each lone UTF-16 surrogate escape (`\ud800` without its pair,
/// which the browser's `JSON.stringify` writes for a title cut in two) as
/// `\ufffd`: serde reads no lone surrogate, and one title must not cost the
/// whole list. The extension makes its strings well formed too.
pub fn well_formed(json: &[u8]) -> Cow<'_, [u8]> {
    let mut out: Option<Vec<u8>> = None;
    let mut i = 0;
    while i < json.len() {
        if json[i] != b'\\' {
            i += 1;
            continue;
        }
        let Some(unit) = escaped_unit(json, i) else {
            i += 2;
            continue;
        };
        let paired =
            (HIGH..LOW).contains(&unit) && escaped_unit(json, i + 6).is_some_and(|u| (LOW..END).contains(&u));
        if paired {
            i += 12;
            continue;
        }
        if (HIGH..END).contains(&unit) {
            out.get_or_insert_with(|| json.to_vec())[i..i + 6].copy_from_slice(b"\\ufffd");
        }
        i += 6;
    }
    out.map_or(Cow::Borrowed(json), Cow::Owned)
}

/// UTF-16 surrogates: high from `HIGH`, low from `LOW`, up to `END`.
const HIGH: u32 = 0xD800;
const LOW: u32 = 0xDC00;
const END: u32 = 0xE000;

/// The code unit of a `\uXXXX` escape starting at `at`.
fn escaped_unit(json: &[u8], at: usize) -> Option<u32> {
    if json.get(at..at + 2)? != b"\\u" {
        return None;
    }
    let hex = std::str::from_utf8(json.get(at + 2..at + 6)?).ok()?;
    u32::from_str_radix(hex, 16).ok()
}

/// One native messaging message: its length (4 bytes, this machine's order)
/// and its bytes; `None` when the stream ended between messages.
pub fn read_frame(reader: &mut impl Read) -> Result<Option<Vec<u8>>> {
    let mut size = [0u8; 4];
    match reader.read_exact(&mut size) {
        Ok(()) => {}
        Err(e) if e.kind() == ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e.into()),
    }
    let len = usize::try_from(u32::from_ne_bytes(size)).unwrap_or(usize::MAX);
    if len > FRAME_MAX {
        bail!("a message of {len} bytes");
    }
    let mut bytes = vec![0u8; len];
    reader.read_exact(&mut bytes)?;
    Ok(Some(bytes))
}

#[cfg(test)]
#[path = "browser_tab_host_tests.rs"]
mod tests;
