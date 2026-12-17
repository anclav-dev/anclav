//! What the profile's browser sees of the machine's `/tmp` and the user's home,
//! and the limits it starts with while an agent on the host may drive it
//! (ADR 0031 § 5).
//!
//! A normal start sees the machine's `/tmp` and the whole home, as any program
//! of the person's does. While an agent may drive it, it has a `/tmp` and
//! `/dev/shm` of its own and sees its own data, its add-ons, its font cache and
//! the Downloads folder of the home only, never the hidden folders where the
//! harnesses keep their sign-ins, and starts with the enterprise policies
//! below: no `file://` page but its check page, no developer tools, no
//! `about:config`, `about:profiles`, `about:support`, `about:addons`, no
//! password manager (`about:logins`), no add-on but the persona's own. It runs
//! in a PID namespace of its own.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "used by the Linux-only modules")
)]

use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use anclav_domain::manifest_gecko_id;
use anyhow::Result;
use serde_json::{Map, Value, json};

use crate::browser_plan::CHECK_URL;

/// Root's folder laid over the browser's install folder while an agent may
/// drive it: `distribution/policies.json` in it is read by the browser at start.
pub const LIMITS_DIR: &str = "/run/browser/limits";
/// Fontconfig's cache of the browser's fonts, in the home (made before a start).
pub const FONT_CACHE_DIR: &str = ".cache/fontconfig";
/// Root's folder for the display's socket while an agent may drive the browser:
/// laid in as the browser's `/tmp/.X11-unix` (its `/tmp` is its own), so the
/// window watcher outside it still reaches the display at [`X11_SOCKET`].
pub const X11_DIR: &str = "/run/browser/x11";
pub const X11_SOCKET: &str = "/run/browser/x11/X1";
/// An add-on's `manifest.json` is far smaller than this.
pub const MANIFEST_MAX: u64 = 1024 * 1024;

/// How `unshare` starts the browser's namespace: a mount namespace, as before
/// agent control existed; while an agent may drive it, a PID namespace too, so
/// its `/proc` (mounted by the script, after the fork) lists only its own
/// processes and no `/proc/<pid>/root` leads into another process's view of
/// the machine. Its processes end with the namespace's first.
pub fn unshare_args(limited: bool) -> &'static [&'static str] {
    if limited {
        &[
            "--mount",
            "--pid",
            "--fork",
            "--kill-child",
            "--propagation",
            "private",
        ]
    } else {
        &["--mount", "--propagation", "private"]
    }
}

/// How `nsenter` joins the running browser's namespaces as `target` (a process
/// in them, see [`unshare_args`]), into its root and working folder.
pub fn enter_args(target: u32, limited: bool) -> Vec<String> {
    let mut args = vec![
        "nsenter".to_owned(),
        "--target".to_owned(),
        target.to_string(),
        "--mount".to_owned(),
    ];
    if limited {
        args.push("--pid".to_owned());
    }
    args.extend(["--root", "--wd", "--"].map(str::to_owned));
    args
}

/// The enterprise policies of an agent's control, allowing the add-ons `ids`
/// (the persona's own) and no other: no install from a site or a file, no
/// `about:addons` to change them. The check page (`CHECK_URL`) stays reachable:
/// the exit check opens it.
pub fn policies(ids: &[String]) -> String {
    let mut extensions = Map::new();
    extensions.insert("*".into(), json!({ "installation_mode": "blocked" }));
    for id in ids {
        extensions.insert(id.clone(), json!({ "installation_mode": "allowed" }));
    }
    let policies = json!({
        "policies": {
            "BlockAboutAddons": true,
            "BlockAboutConfig": true,
            "BlockAboutProfiles": true,
            "BlockAboutSupport": true,
            "DisableDeveloperTools": true,
            "ExtensionSettings": extensions,
            "InstallAddonsPermission": { "Default": false },
            "PasswordManagerEnabled": false,
            "WebsiteFilter": {
                "Block": ["file:///*"],
                "Exceptions": [CHECK_URL]
            }
        }
    });
    format!("{policies:#}\n")
}

/// The ids of the add-ons the browser's configuration (`CAMOU_CONFIG`) loads,
/// each from its folder's `manifest.json`, read through `read` (given the
/// manifest's path as the browser sees it). One without an id of its own gets
/// a passing one from the browser, which the policies cannot allow: it stays
/// off while an agent may drive.
pub fn addon_ids(config: &str, read: impl Fn(&str) -> Option<Vec<u8>>) -> Vec<String> {
    let Ok(config) = serde_json::from_str::<Value>(config) else {
        return Vec::new();
    };
    let dirs = config["addons"].as_array().map(Vec::as_slice).unwrap_or_default();
    let mut ids = Vec::new();
    for dir in dirs.iter().filter_map(Value::as_str) {
        match read(&format!("{dir}/manifest.json")).and_then(|m| manifest_gecko_id(&m)) {
            Some(id) if !ids.contains(&id) => ids.push(id),
            Some(_) => {}
            None => {
                eprintln!("guest-agent: an add-on without an id of its own stays off under agent control");
            }
        }
    }
    ids
}

/// What the browser sees of `/tmp` and `/home` (its namespace, `$root`): the
/// machine's own in a normal start; while an agent may drive it (`$limits`
/// set), a `/tmp` and `/dev/shm` of its own with [`X11_DIR`] laid in for the
/// display's socket, a small tmpfs home owned by the user with its own folders
/// and Downloads bound in (its add-ons, tab sleeper, tab list and the tab
/// list's host description read-only: the guest agent writes them while it is
/// closed), and `$limits` laid over its install
/// folder. A link is never bound (it could lead anywhere).
macro_rules! browser_places {
    () => {
        r#"if [ -z "$limits" ]; then
  for d in tmp home; do mount --rbind "/$d" "$root/$d"; done
else
  mount -t tmpfs -o mode=1777,nosuid,nodev tmpfs "$root/tmp"
  if [ -d "$root/dev/shm" ]; then mount -t tmpfs -o mode=1777,nosuid,nodev tmpfs "$root/dev/shm"; fi
  mkdir -m 1777 "$root/tmp/.X11-unix"
  mount --bind /run/browser/x11 "$root/tmp/.X11-unix"
  mount -t tmpfs -o mode=0755,size=64m tmpfs "$root/home"
  spot() { if [ -d "$p" ] && [ ! -L "$p" ]; then mkdir -p "$root$p"; fi; }
  lay() {
    if [ -d "$p" ] && [ ! -L "$p" ] && [ -d "$root$p" ]; then
      mount --bind "$p" "$root$p"
      if [ -n "$ro" ]; then mount -o remount,ro,bind "$root$p"; fi
    fi
  }
  mkdir -p "$root$home"
  for step in spot lay; do
    ro=
    for p in "$home/.local/share/browser" "$home/.cache/fontconfig" "$home/Downloads"; do $step; done
    ro=1
    for p in "$home/.local/share/browser-addons" "$home/.local/share/tab-sleeper" "$home/.local/share/tab-list" \
      "$home/.mozilla/native-messaging-hosts" "$home/.config/mozilla/native-messaging-hosts"; do $step; done
    if [ "$step" = spot ]; then chown -R "$user:" "$root$home"; chmod 0700 "$root$home"; fi
  done
  mount -t overlay overlay -o "lowerdir=$limits:$root/opt/browser" "$root/opt/browser"
fi
"#
    };
}
pub(crate) use browser_places;

/// What is laid into the browser's root besides the layer: an extracted
/// browser update, the agent's limits and the tab list's host.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Laid<'a> {
    pub update: Option<&'a str>,
    pub limits: Option<&'a str>,
    /// The agent's binary, laid in as the tab list's host (ADR 0009).
    pub tab_host: Option<&'a str>,
}

/// Lays out [`LIMITS_DIR`] (allowing the add-ons `ids`) and [`X11_DIR`] for a
/// start an agent may drive and returns the limits for the script; `None`
/// (nothing laid over) otherwise.
pub fn prepare(agent_control: bool, ids: &[String]) -> Result<Option<&'static str>> {
    if !agent_control {
        return Ok(None);
    }
    write_under(Path::new(LIMITS_DIR), &policies(ids))?;
    display_folder(Path::new(X11_DIR))?;
    Ok(Some(LIMITS_DIR))
}

/// `dir` as a fresh `/tmp/.X11-unix`: root's, open to all with the sticky bit
/// (the display server makes its socket there as the user), without an earlier
/// start's socket.
fn display_folder(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o1777))?;
    match fs::remove_file(dir.join("X1")) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

/// `dir/distribution/policies.json`, readable by all and written by root only.
fn write_under(dir: &Path, policies: &str) -> Result<()> {
    let distribution = dir.join("distribution");
    fs::create_dir_all(&distribution)?;
    for d in [dir, distribution.as_path()] {
        fs::set_permissions(d, fs::Permissions::from_mode(0o755))?;
    }
    let file = distribution.join("policies.json");
    fs::write(&file, policies)?;
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644))?;
    Ok(())
}

#[cfg(test)]
#[path = "browser_limits_tests.rs"]
mod tests;
