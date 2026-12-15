//! How the profile's browser is run (ADR 0009), without touching the system: the
//! places, the script that builds its mount namespace and starts the display
//! server and the browser, and the browser's preferences. Values reach the script
//! as arguments, never inside its text.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "used by the Linux-only modules")
)]

use std::path::Path;

use anclav_domain::BrowserOs;

/// Where the shared layer is mounted, the browser's root is put together, and the
/// screen's socket lives. Plain names.
pub const LAYER_DIR: &str = "/run/browser/layer";
pub const ROOT_DIR: &str = "/run/browser/root";
pub const VIEW_DIR: &str = "/run/browser/view";
/// The display server's socket, inside `VIEW_DIR` (seen as `/run/view` by it).
pub const VIEW_SOCKET: &str = "/run/browser/view/screen";
/// The browser's own session bus address, beside it: a second start of the
/// browser hands its page to the running one over this bus (Firefox's remote).
pub const BUS_FILE: &str = "/run/browser/view/bus";
/// Where something in the machine asks for a page (`x-www-browser`, `xdg-open`).
pub const OPEN_SOCKET: &str = "/run/browser/open";
/// Camoufox in the layer.
pub const BROWSER_BIN: &str = "/opt/browser/camoufox";
/// The browser's profile, in the user's home.
pub const PROFILE_SUBDIR: &str = anclav_domain::BROWSER_DATA_DIR;
/// The layer's disk: the machine's third, after its own and the system layer
/// (ADR 0012); a squashfs starts with [`SQUASHFS_MAGIC`].
pub const LAYER_DISK: &str = "/dev/vdc";
pub const SQUASHFS_MAGIC: &[u8; 4] = b"hsqs";

/// ISO 9660 disks attached after the root and system layers: the person's fonts
/// (`VOLUME_ID = "FONTS"`, ADR 0013) and an optional browser update override
/// (`VOLUME_ID = "CAMOUFOX"`). Identified deterministically by Primary Volume
/// Descriptor Volume ID at sector 16 offset 40, regardless of virtio-blk order.
pub const ISO_DISKS: [&str; 3] = ["/dev/vdc", "/dev/vdd", "/dev/vde"];
pub const ISO_PVD_AT: u64 = 16 * 2048;
pub const ISO_PVD_HEADER: &[u8; 7] = b"\x01CD001\x01";
pub const ISO_VOL_ID_OFFSET: usize = 40;
pub const ISO_VOL_ID_LEN: usize = 32;
pub const FONTS_VOLUME_ID: &str = "FONTS";
pub const OVERRIDE_VOLUME_ID: &str = "CAMOUFOX";
pub const OVERRIDE_CACHE_DIR: &str = "/var/cache/browser";
pub const OVERRIDE_MOUNT_DIR: &str = "/run/browser/override-iso";
pub const FONTS_DIR: &str = "/usr/share/fonts";
/// The persona's fontconfig, every system's, in the screen's folder (memory),
/// and as the browser's root sees it.
pub const FONTS_CONF: &str = "/run/browser/view/fonts.conf";
pub const FONTS_CONF_SEEN: &str = "/run/view/fonts.conf";
/// Window manager config, in the screen's folder (memory, seen as `/run/view/openbox-rc.xml`).
pub const OPENBOX_RC: &str = "/run/browser/view/openbox-rc.xml";
/// Minimal window manager config: borderless maximized normal windows so the
/// browser fills `Xvnc` edge-to-edge on every dynamic resize while keeping
/// dialogs usable and `Alt+Tab` / `Alt+Shift+Tab` window switching active.
pub const OPENBOX_RC_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<openbox_config xmlns="http://openbox.org/3.4/rc">
  <resistance><strength>0</strength><screen_edge_strength>0</screen_edge_strength></resistance>
  <focus><focusNew>yes</focusNew><followMouse>no</followMouse></focus>
  <placement><policy>Smart</policy><center>yes</center><monitor>Primary</monitor></placement>
  <theme><keepBorder>no</keepBorder></theme>
  <desktops><number>1</number><firstdesk>1</firstdesk><popupTime>0</popupTime></desktops>
  <margins><top>0</top><bottom>0</bottom><left>0</left><right>0</right></margins>
  <keyboard>
    <keybind key="A-Tab">
      <action name="NextWindow"><dialog>none</dialog><bar>no</bar>
        <finalactions><action name="Focus"/><action name="Raise"/><action name="Unshade"/></finalactions>
      </action>
    </keybind>
    <keybind key="A-S-Tab">
      <action name="PreviousWindow"><dialog>none</dialog><bar>no</bar>
        <finalactions><action name="Focus"/><action name="Raise"/><action name="Unshade"/></finalactions>
      </action>
    </keybind>
  </keyboard>
  <mouse>
    <context name="Client">
      <mousebind button="Left" action="Press"><action name="Focus"/><action name="Raise"/></mousebind>
      <mousebind button="Middle" action="Press"><action name="Focus"/><action name="Raise"/></mousebind>
      <mousebind button="Right" action="Press"><action name="Focus"/><action name="Raise"/></mousebind>
    </context>
  </mouse>
  <applications>
    <application type="normal"><decor>no</decor><maximized>yes</maximized></application>
  </applications>
</openbox_config>
"#;
/// Camoufox's fontconfig per system, its font groups and which systems read
/// each (`groups.json`), in the layer.
pub const FONTCONFIG_DIR: &str = "/opt/browser/fontconfig";
pub const FONT_GROUPS_DIR: &str = "/opt/browser/fonts";

/// Camoufox's fontconfig of a system, reading only `dirs`: its font folder is
/// named relative to where it starts; `None` if the template has no such line.
pub fn fonts_conf(template: &str, dirs: &[String]) -> Option<String> {
    const RELATIVE: &str = r#"<dir prefix="cwd">fonts</dir>"#;
    let named: Vec<String> = dirs.iter().map(|d| format!("<dir>{d}</dir>")).collect();
    template
        .contains(RELATIVE)
        .then(|| template.replacen(RELATIVE, &named.join("\n\t"), 1))
}

/// The layer's font groups `os` reads, from Camoufox's `groups.json`
/// (`{"readBy": {"lin": [...], "win": [...], "mac": [...]}}`).
pub fn font_groups(groups_json: &str, os: BrowserOs) -> Option<Vec<String>> {
    let key = match os {
        BrowserOs::Linux => "lin",
        BrowserOs::Windows => "win",
        BrowserOs::MacOs => "mac",
    };
    let groups: serde_json::Value = serde_json::from_str(groups_json).ok()?;
    groups["readBy"][key]
        .as_array()?
        .iter()
        .map(|g| {
            g.as_str()
                .filter(|g| g.bytes().all(|b| b.is_ascii_uppercase()))
                .map(str::to_owned)
        })
        .collect()
}

/// The browser's root as the scripts below make it, in their own mount
/// namespace: the layer over the machine's root, read-only, with the machine's
/// own `/proc`, `/sys`, `/dev`, `/tmp` and `/home`.
macro_rules! over_layer {
    () => {
        r#"mount -t overlay overlay -o "lowerdir=$layer:/" "$root"
mount -t proc proc "$root/proc"
for d in sys dev tmp home; do mount --rbind "/$d" "$root/$d"; done
"#
    };
}

/// Runs as root under `unshare --mount --propagation private`: the layer over the
/// machine's root, read-only, with the machine's own `/proc`, `/sys`, `/dev`,
/// `/tmp` and `/home`, and the screen's folder; then, as the user, a session bus
/// of its own, the display server on a Unix socket only (no TCP, no X over TCP)
/// and the browser; it prints [`READY_LINE`] once the browser takes pages from a
/// second start (its remote is on the bus). When the browser ends, the display
/// server and the bus watch go too. The persona's fonts (ADR 0013): its
/// fontconfig file, and for Windows or macOS the disk of the person's fonts
/// mounted read-only at [`FONTS_DIR`] of the root, seen by nothing else in the
/// machine.
/// Arguments: layer, root, view folder, user, home, width, height, the
/// browser's configuration, the fonts' disk, the fontconfig file, and an
/// optional extracted browser override dir (each empty for none), then an
/// optional page.
pub const SCRIPT: &str = concat!(
    r#"set -eu
layer=$1 root=$2 view=$3 user=$4 home=$5 width=$6 height=$7 config=$8 fonts=$9 fontconf=${10} override_dir=${11}
shift 11
"#,
    over_layer!(),
    r#"mount -t tmpfs -o mode=0755 tmpfs "$root/run"
mkdir -p "$root/run/view"
mount --bind "$view" "$root/run/view"
if [ -n "$override_dir" ]; then
  mount --bind "$override_dir" "$root/opt/browser"
  mount -o remount,ro,bind "$root/opt/browser"
fi
if [ -n "$fonts" ]; then
  mount -t iso9660 -o ro,nodev,nosuid,noexec "$fonts" "$root/usr/share/fonts"
fi
exec chroot "$root" setpriv --reuid="$user" --regid="$user" --init-groups --reset-env \
  env HOME="$home" USER="$user" PATH=/usr/bin:/bin DISPLAY=:1 GTK_OVERLAY_SCROLLING=1 CAMOU_CONFIG="$config" \
  ${fontconf:+"FONTCONFIG_FILE=$fontconf"} \
  dbus-run-session -- sh -c '
    echo "$DBUS_SESSION_BUS_ADDRESS" > /run/view/bus
    MALLOC_ARENA_MAX=2 Xvnc :1 -geometry "$0" -depth 24 -dpi 96 -FrameRate 60 -CompareFB 1 \
      -nolisten tcp -rfbport -1 -rfbunixpath /run/view/screen -rfbunixmode 0600 -SecurityTypes None \
      -AlwaysShared -SendPrimary=0 -SendCutText=1 -AcceptCutText=1 \
      -AcceptSetDesktopSize=1 -desktop browser >/dev/null 2>&1 &
    screen=$!
    trap "kill $screen 2>/dev/null" EXIT
    while [ ! -S /tmp/.X11-unix/X1 ]; do sleep 0.05; done
    wm=""
    if command -v openbox >/dev/null 2>&1; then
      openbox --config-file /run/view/openbox-rc.xml >/dev/null 2>&1 &
      wm=$!
    elif command -v matchbox-window-manager >/dev/null 2>&1; then
      matchbox-window-manager -use_titlebar no -use_cursor yes >/dev/null 2>&1 &
      wm=$!
    fi
    rm -f /run/view/names; mkfifo /run/view/names
    dbus-monitor --address "$DBUS_SESSION_BUS_ADDRESS" \
      "type=signal,sender=org.freedesktop.DBus,member=NameOwnerChanged,arg0namespace=org.mozilla" \
      >/run/view/names 2>/dev/null &
    monitor=$!
    trap "kill $screen $monitor $wm 2>/dev/null" EXIT
    exec 3</run/view/names
    while read -r line <&3; do case $line in *member=NameLost*) break;; esac; done
    lp_threads=$(nproc 2>/dev/null || echo 2)
    [ "$lp_threads" -gt 4 ] && lp_threads=4
    [ "$lp_threads" -lt 2 ] && lp_threads=2
    LP_NUM_THREADS="$lp_threads" MALLOC_ARENA_MAX=2 MESA_SHADER_CACHE_MAX_SIZE=64M \
      /opt/browser/camoufox --profile "$HOME/.local/share/browser" "$@" >/dev/null &
    browser=$!
    (while read -r line; do case $line in *\"org.mozilla.*) echo ready; break;; esac; done <&3
     kill $monitor 2>/dev/null) &
    exec 3<&-
    wait $browser
  ' "${width}x${height}" "$@"
"#
);

/// Runs a command of the browser's root as the user, for work on the browser's
/// data while it is closed (`sqlite3`, `rm`): under `unshare --mount
/// --propagation private`, the root as [`SCRIPT`] makes it, with an empty
/// `/run`. Arguments: layer, root, user, home, then the command.
pub const DATA_SCRIPT: &str = concat!(
    r#"set -eu
layer=$1 root=$2 user=$3 home=$4
shift 4
"#,
    over_layer!(),
    r#"mount -t tmpfs -o mode=0755 tmpfs "$root/run"
exec chroot "$root" setpriv --reuid="$user" --regid="$user" --init-groups --reset-env \
  env HOME="$home" USER="$user" PATH=/usr/bin:/bin "$@"
"#
);

/// The page that lays what the browser shows of itself beside the persona, in
/// the screen's folder (memory only), and how the browser reaches it.
pub const CHECK_FILE: &str = "/run/browser/view/check.html";
pub const CHECK_URL: &str = "file:///run/view/check.html";

/// What the script prints once the browser's remote is on its session bus: from
/// then on a second start hands its page over instead of clashing on the profile.
pub const READY_LINE: &str = "ready";

/// Preferences written to the browser's profile before each start: nothing of
/// its own phones home, WebRTC offers no address of the machine, and Ctrl+Q
/// quits without asking (the app closes it so, `browser_quit`).
pub const PREFS: &str = r#"user_pref("app.update.auto", false);
user_pref("app.update.enabled", false);
user_pref("browser.shell.checkDefaultBrowser", false);
user_pref("browser.startup.homepage_override.mstone", "ignore");
user_pref("datareporting.healthreport.uploadEnabled", false);
user_pref("datareporting.policy.dataSubmissionEnabled", false);
user_pref("toolkit.telemetry.enabled", false);
user_pref("toolkit.telemetry.unified", false);
user_pref("app.normandy.enabled", false);
user_pref("app.shield.optoutstudies.enabled", false);
user_pref("browser.safebrowsing.malware.enabled", false);
user_pref("browser.safebrowsing.phishing.enabled", false);
user_pref("browser.safebrowsing.downloads.enabled", false);
user_pref("extensions.getAddons.cache.enabled", false);
user_pref("media.gmp-manager.updateEnabled", false);
user_pref("media.gmp-gmpopenh264.enabled", false);
user_pref("media.gmp-widevinecdm.enabled", false);
user_pref("network.captive-portal-service.enabled", false);
user_pref("network.connectivity-service.enabled", false);
user_pref("network.trr.mode", 5);
user_pref("media.peerconnection.ice.obfuscate_host_addresses", true);
user_pref("media.peerconnection.ice.default_address_only", true);
user_pref("browser.warnOnQuitShortcut", false);
user_pref("browser.link.open_newwindow", 3);
user_pref("browser.link.open_newwindow.restriction", 0);
user_pref("browser.link.open_newwindow.override.external", 3);
// Automatic tab unloading on Linux (matches macOS/Windows Firefox defaults)
user_pref("browser.tabs.unloadOnLowMemory", true);
user_pref("browser.low_commit_space_threshold_mb", 768);
user_pref("browser.low_commit_space_threshold_percent", 20);
user_pref("browser.tabs.min_inactive_duration_before_unload", 300000);
// Override Camoufox's eager session restore (restore tabs lazily on click like stock Firefox/LibreWolf)
user_pref("browser.sessionstore.restore_on_demand", true);
user_pref("browser.sessionstore.restore_tabs_lazily", true);
// Bound decoded image / memory / media caches (enabled, never disabled — no timing tell)
user_pref("image.mem.surfacecache.max_size_kb", 65536);
user_pref("image.mem.surfacecache.min_expiration_ms", 30000);
user_pref("browser.cache.memory.capacity", 32768);
user_pref("browser.cache.memory.max_entry_size", 4096);
user_pref("media.memory_cache_max_size", 8192);
user_pref("media.memory_caches_combined_limit_kb", 32768);
user_pref("media.memory_caches_combined_limit_pc_sysmem", 2);
// Keep BFCache ON (pageshow.persisted stays true!) but cap to 1 snapshot instead of 8
user_pref("browser.sessionhistory.max_total_viewers", 1);
// Keep Fission ON, reduce redundant content & idle prelaunched processes
user_pref("dom.ipc.processCount", 2);
user_pref("dom.ipc.processCount.webIsolated", 1);
user_pref("dom.ipc.processPrelaunch.fission.number", 1);
// Tighten SpiderMonkey nursery, heap watermark, and empty chunk retention
user_pref("javascript.options.mem.nursery.max_kb", 16384);
user_pref("javascript.options.mem.high_water_mark", 128);
user_pref("javascript.options.mem.gc_min_empty_chunk_count", 1);
user_pref("javascript.options.mem.gc_max_empty_chunk_count", 2);
user_pref("javascript.options.mem.gc_balanced_heap_limits", true);
// Authentic GNOME/GTK floating overlay scrollbars on Linux Xvnc (non-Linux personas set OS-authentic styles)
user_pref("widget.gtk.overlay-scrollbars.enabled", true);
// Physics-based smooth scrolling for fluid frame pacing over Xvnc
user_pref("general.smoothScroll.msdPhysics.enabled", true);
"#;

/// Standard English XDG user directories written to `~/.config/user-dirs.dirs`
/// so localized locales (such as `ru_RU.UTF-8`) never create `~/Загрузки`.
pub const XDG_USER_DIRS: &str = r#"XDG_DESKTOP_DIR="$HOME/Desktop"
XDG_DOWNLOAD_DIR="$HOME/Downloads"
XDG_TEMPLATES_DIR="$HOME/Templates"
XDG_PUBLICSHARE_DIR="$HOME/Public"
XDG_DOCUMENTS_DIR="$HOME/Documents"
XDG_MUSIC_DIR="$HOME/Music"
XDG_PICTURES_DIR="$HOME/Pictures"
XDG_VIDEOS_DIR="$HOME/Videos"
"#;

/// Disables `xdg-user-dirs-update` from rewriting `~/.config/user-dirs.dirs`
/// with localized folder names at login.
pub const XDG_USER_DIRS_CONF: &str = "enabled=False\n";

/// A normal browser's settings, which Camoufox turns off for automation: the
/// open tabs come back after a crash, sign-ins and form data are kept, closed
/// tabs can be reopened, downloads save straight to the Downloads folder. Given
/// to a profile once; the person may change them after. Whether the last
/// session comes back at a start is the persona's setting, forced with its
/// other preferences (ADR 0013).
pub const KEPT_PREFS: &str = r#"user_pref("browser.sessionstore.resume_from_crash", true);
user_pref("browser.sessionstore.max_resumed_crashes", 1);
user_pref("browser.sessionstore.privacy_level", 0);
user_pref("browser.sessionstore.max_tabs_undo", 25);
user_pref("browser.sessionstore.max_windows_undo", 3);
user_pref("signon.rememberSignons", true);
user_pref("signon.autofillForms", true);
user_pref("signon.formlessCapture.enabled", true);
user_pref("browser.formfill.enable", true);
user_pref("browser.bookmarks.max_backups", 15);
user_pref("browser.download.useDownloadDir", true);
"#;
/// In the profile once [`KEPT_PREFS`] were given.
pub const KEPT_MARK: &str = ".settings-given";

/// Forces downloads into `<home>/Downloads` regardless of system or browser
/// locale, preventing localized download folders from being created.
pub fn download_dir_prefs(home: &Path) -> String {
    let dir = home.join("Downloads").to_string_lossy().into_owned();
    let quoted = serde_json::Value::String(dir).to_string();
    format!(
        "user_pref(\"browser.download.folderList\", 2);\nuser_pref(\"browser.download.dir\", {quoted});\n"
    )
}

/// HTTP/3 (QUIC) preference based on whether the profile's exit carries UDP:
/// stream-only exits (HTTP/SOCKS5/System/None) drop UDP:443, so disabling
/// HTTP/3 prevents QUIC timeout stalls during interactive verification flows.
pub const fn http3_pref(udp: bool) -> &'static str {
    if udp {
        "user_pref(\"network.http.http3.enable\", true);\n"
    } else {
        "user_pref(\"network.http.http3.enable\", false);\n"
    }
}

/// What the persona's browser reads its fonts from: its fontconfig file, as
/// its root sees it, and for Windows or macOS the disk of the person's fonts
/// (if attached).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BrowserFonts {
    pub disk: Option<String>,
    pub conf: Option<String>,
}

/// The script's arguments after it, for `user` with `home`.
pub fn script_args(
    user: &str,
    home: &str,
    screen: (u16, u16),
    config: &str,
    fonts: &BrowserFonts,
    override_dir: Option<&str>,
    url: Option<&str>,
) -> Vec<String> {
    let mut args = vec![
        LAYER_DIR.to_owned(),
        ROOT_DIR.to_owned(),
        VIEW_DIR.to_owned(),
        user.to_owned(),
        home.to_owned(),
        screen.0.to_string(),
        screen.1.to_string(),
        config.to_owned(),
        fonts.disk.clone().unwrap_or_default(),
        fonts.conf.clone().unwrap_or_default(),
        override_dir.unwrap_or_default().to_owned(),
    ];
    args.extend(url.map(str::to_owned));
    args
}

#[cfg(test)]
#[path = "browser_plan_tests.rs"]
mod tests;
