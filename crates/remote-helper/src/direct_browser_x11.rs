//! X11/Xvnc helpers for `DirectHost` userspace browser (`direct_browser`):
//! pure-Rust `.Xauthority` binary record generation (`MIT-MAGIC-COOKIE-1`),
//! display probing (`1..=63`), hardened `user.js` privacy preferences, and
//! `openbox` / setup hints.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use anclav_domain::{
    DISCARDED_TAB_USER_CHROME_CSS, LEGACY_TAB_SLEEPER_REL_DIR, TAB_SLEEPER_FILES, TAB_SLEEPER_REL_DIR,
    TAB_SLEEPER_USER_CHROME_PREF, tab_sleeper_background_js, tab_sleeper_manifest_json,
};
use anclav_vmm_protocol::VIEW_SOCKET;

use crate::direct_browser_jail::terminate_child;

const BROWSER_CACHE_REL: &str = ".local/share/anclav/browser/camoufox";
const FAMILY_LOCAL: u16 = 256;
const AUTH_PROTO: &[u8] = b"MIT-MAGIC-COOKIE-1";
pub(crate) const XAUTH_FILE: &str = ".Xauthority";
pub(crate) const BROWSER_LOG_FILE: &str = "browser.log";
const BROWSER_LOG_TAIL_BYTES: usize = 1024;
const BROWSER_LOG_TAIL_U64: u64 = 1024;
const BROWSER_LOG_TAIL_I64: i64 = 1024;
pub(crate) const AUX_CLOSE_GRACE: Duration = Duration::from_millis(500);
const DISPLAY_WAIT: Duration = Duration::from_secs(5);

pub(crate) const OPENBOX_RC: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<openbox_config xmlns="http://openbox.org/3.4/rc">
  <theme><keepBorder>no</keepBorder></theme>
  <desktops><number>1</number><firstdesk>1</firstdesk></desktops>
  <applications><application type="normal"><decor>no</decor><maximized>yes</maximized></application></applications>
</openbox_config>
"#;

const BASE_PREFS: &str = r#"user_pref("app.update.auto", false);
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
"#;

pub(crate) fn encode_xauthority(hostname: &str, display: u8, cookie: &[u8; 16]) -> Vec<u8> {
    let disp = display.to_string();
    let host_b = hostname.as_bytes();
    let disp_b = disp.as_bytes();
    let mut out = Vec::with_capacity(10 + host_b.len() + disp_b.len() + AUTH_PROTO.len() + cookie.len());
    out.extend_from_slice(&FAMILY_LOCAL.to_be_bytes());
    let push_field = |buf: &mut Vec<u8>, bytes: &[u8]| {
        let len = u16::try_from(bytes.len()).unwrap_or(u16::MAX);
        buf.extend_from_slice(&len.to_be_bytes());
        buf.extend_from_slice(&bytes[..usize::from(len)]);
    };
    push_field(&mut out, host_b);
    push_field(&mut out, disp_b);
    push_field(&mut out, AUTH_PROTO);
    push_field(&mut out, cookie);
    out
}

pub(crate) fn write_xauthority(path: &Path, display: u8) -> Result<(), String> {
    let mut cookie = [0u8; 16];
    File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut cookie))
        .map_err(|e| format!("read /dev/urandom: {e}"))?;
    let host = fs::read_to_string("/proc/sys/kernel/hostname")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("HOSTNAME").ok().filter(|s| !s.is_empty()))
        .unwrap_or_else(|| "localhost".to_owned());
    let record = encode_xauthority(&host, display, &cookie);
    let _ = fs::remove_file(path);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|e| format!("create Xauthority: {e}"))?;
    file.write_all(&record)
        .map_err(|e| format!("write Xauthority: {e}"))?;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    Ok(())
}

pub(crate) fn pick_display() -> Result<u8, String> {
    pick_display_in(Path::new("/tmp"), Path::new("/tmp/.X11-unix"))
}

pub(crate) fn pick_display_in(lock_dir: &Path, sock_dir: &Path) -> Result<u8, String> {
    for d in 1..=63u8 {
        let lock = lock_dir.join(format!(".X{d}-lock"));
        let sock = sock_dir.join(format!("X{d}"));
        if fs::symlink_metadata(&lock).is_err() && fs::symlink_metadata(&sock).is_err() {
            return Ok(d);
        }
    }
    Err("no free X11 display available".into())
}

pub(crate) fn find_camoufox(home: &Path) -> Option<PathBuf> {
    for c in [
        home.join(BROWSER_CACHE_REL),
        PathBuf::from("/opt/browser/camoufox"),
    ] {
        if c.is_file() {
            return Some(c);
        }
    }
    command_exists("camoufox").then(|| PathBuf::from("camoufox"))
}

pub(crate) fn command_exists(name: &str) -> bool {
    Command::new("sh")
        .args(["-c", "command -v \"$1\" >/dev/null 2>&1", "--", name])
        .status()
        .is_ok_and(|s| s.success())
}

pub(crate) fn spawn_openbox(run_dir: &Path, display: u8, xauth: &Path) -> Option<Child> {
    if !command_exists("openbox") {
        return None;
    }
    let rc = run_dir.join("openbox-rc.xml");
    let _ = fs::write(&rc, OPENBOX_RC);
    Command::new("openbox")
        .env("DISPLAY", format!(":{display}"))
        .env("XAUTHORITY", xauth)
        .arg("--config-file")
        .arg(&rc)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()
}

/// The browser's only way out (W32-06), written after everything else so no other
/// preference undoes it: every connection and every name through the egress
/// socket (`direct_egress`), which reaches public addresses only; never straight
/// from the server, never past the proxy when it fails, no UDP (HTTP/3, WebRTC)
/// around it, no names resolved here.
fn egress_prefs(socket: &Path) -> String {
    let target = serde_json::to_string(&format!("file://{}", socket.display())).unwrap_or_default();
    format!(
        "user_pref(\"network.proxy.type\", 1);\n\
         user_pref(\"network.proxy.socks\", {target});\n\
         user_pref(\"network.proxy.socks_port\", 0);\n\
         user_pref(\"network.proxy.socks_version\", 5);\n\
         user_pref(\"network.proxy.socks_remote_dns\", true);\n\
         user_pref(\"network.proxy.socks5_remote_dns\", true);\n\
         user_pref(\"network.proxy.http\", \"\");\n\
         user_pref(\"network.proxy.ssl\", \"\");\n\
         user_pref(\"network.proxy.share_proxy_settings\", false);\n\
         user_pref(\"network.proxy.no_proxies_on\", \"\");\n\
         user_pref(\"network.proxy.allow_hijacking_localhost\", true);\n\
         user_pref(\"network.proxy.failover_direct\", false);\n\
         user_pref(\"network.http.http3.enable\", false);\n\
         user_pref(\"media.peerconnection.ice.proxy_only\", true);\n\
         user_pref(\"network.dns.disablePrefetch\", true);\n\
         user_pref(\"network.predictor.enabled\", false);\n"
    )
}

/// The profile's `user.js`: the base privacy preferences, the person's own, and
/// the way out (`egress`, last).
pub(crate) fn write_user_js(
    profile_dir: &Path,
    prefs: &str,
    tab_sleeper: bool,
    egress: &Path,
) -> std::io::Result<()> {
    let mut body = String::from(BASE_PREFS);
    if !prefs.is_empty() {
        body.push_str(prefs);
        if !body.ends_with('\n') {
            body.push('\n');
        }
    }
    if tab_sleeper && !body.contains("toolkit.legacyUserProfileCustomizations.stylesheets") {
        body.push_str(TAB_SLEEPER_USER_CHROME_PREF);
    }
    body.push_str(&egress_prefs(egress));
    let path = profile_dir.join("user.js");
    fs::write(&path, body)?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600))
}

fn write_private_regular(path: &Path, content: &str) {
    if let Ok(meta) = fs::symlink_metadata(path)
        && !meta.file_type().is_file()
    {
        return;
    }
    let _ = fs::write(path, content);
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
}

pub(crate) fn write_tab_sleeper(home: &Path, profile_dir: &Path, discard_minutes: u32) {
    // Where earlier versions put it, under a folder named after this project.
    let legacy = home.join(LEGACY_TAB_SLEEPER_REL_DIR);
    if fs::symlink_metadata(&legacy).is_ok_and(|m| m.is_dir()) {
        for file in TAB_SLEEPER_FILES {
            let _ = fs::remove_file(legacy.join(file));
        }
        let _ = fs::remove_dir(&legacy);
        if let Some(parent) = legacy.parent() {
            let _ = fs::remove_dir(parent);
        }
    }
    let chrome_css = profile_dir.join("chrome").join("userChrome.css");
    if discard_minutes > 0 {
        let ext_dir = home.join(TAB_SLEEPER_REL_DIR);
        if fs::create_dir_all(&ext_dir).is_ok() {
            let _ = fs::set_permissions(&ext_dir, fs::Permissions::from_mode(0o700));
            write_private_regular(&ext_dir.join("manifest.json"), tab_sleeper_manifest_json());
            write_private_regular(
                &ext_dir.join("background.js"),
                &tab_sleeper_background_js(discard_minutes),
            );
        }
        let chrome_dir = profile_dir.join("chrome");
        if fs::create_dir_all(&chrome_dir).is_ok() {
            let _ = fs::set_permissions(&chrome_dir, fs::Permissions::from_mode(0o700));
            write_private_regular(&chrome_css, DISCARDED_TAB_USER_CHROME_CSS);
        }
    } else if let Ok(meta) = fs::symlink_metadata(&chrome_css)
        && meta.file_type().is_file()
    {
        write_private_regular(&chrome_css, "");
    }
}

pub(crate) fn open_browser_log(run_dir: &Path) -> Option<File> {
    let path = run_dir.join(BROWSER_LOG_FILE);
    let _ = fs::remove_file(&path);
    let file = OpenOptions::new()
        .append(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .ok()?;
    let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    Some(file)
}

pub(crate) fn stdio_from_log(log: Option<&File>) -> Stdio {
    log.and_then(|f| f.try_clone().ok())
        .map_or_else(Stdio::null, Stdio::from)
}

pub(crate) fn read_browser_log_tail(run_dir: &Path) -> Option<String> {
    let mut file = File::open(run_dir.join(BROWSER_LOG_FILE)).ok()?;
    let len = file.metadata().ok()?.len();
    let truncated = len > BROWSER_LOG_TAIL_U64;
    if truncated {
        file.seek(SeekFrom::End(-BROWSER_LOG_TAIL_I64)).ok()?;
    }
    let mut buf = Vec::with_capacity(BROWSER_LOG_TAIL_BYTES);
    file.take(BROWSER_LOG_TAIL_U64 * 2).read_to_end(&mut buf).ok()?;
    let mut slice = if buf.len() > BROWSER_LOG_TAIL_BYTES {
        &buf[buf.len() - BROWSER_LOG_TAIL_BYTES..]
    } else {
        buf.as_slice()
    };
    if truncated || buf.len() > BROWSER_LOG_TAIL_BYTES {
        while let Some(&b) = slice.first()
            && (b & 0b1100_0000) == 0b1000_0000
        {
            slice = &slice[1..];
        }
    }
    let text = String::from_utf8_lossy(slice);
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

pub(crate) fn with_browser_log(run_dir: &Path, msg: String) -> String {
    match read_browser_log_tail(run_dir) {
        Some(tail) => format!("{msg}: {tail}"),
        None => msg,
    }
}

pub(crate) fn xvnc_ready(x11_sock: &Path, view_sock: &Path) -> bool {
    x11_sock.exists() && UnixStream::connect(view_sock).is_ok()
}

pub(crate) fn spawn_xvnc(
    run_dir: &Path,
    screen: (u16, u16),
    stderr_log: Option<&File>,
) -> Result<(u8, PathBuf, Child), String> {
    if !command_exists("Xvnc") {
        return Err("Xvnc not found on VPS (install tigervnc-standalone-server)".into());
    }
    let view_sock = run_dir.join(VIEW_SOCKET);
    let _ = fs::remove_file(&view_sock);
    let display = pick_display()?;
    let xauth = run_dir.join(XAUTH_FILE);
    write_xauthority(&xauth, display)?;
    let geom = format!("{}x{}", screen.0.max(640), screen.1.max(480));
    let mut xvnc = Command::new("Xvnc")
        .arg(format!(":{display}"))
        .arg("-auth")
        .arg(&xauth)
        .args([
            "-geometry",
            &geom,
            "-depth",
            "24",
            "-dpi",
            "96",
            "-FrameRate",
            "60",
            "-CompareFB",
            "1",
            "-nolisten",
            "tcp",
            "-rfbport",
            "-1",
            "-rfbunixpath",
            &view_sock.to_string_lossy(),
            "-rfbunixmode",
            "0600",
            "-SecurityTypes",
            "None",
            "-AlwaysShared",
            "-SendPrimary=0",
            "-SendCutText=1",
            "-AcceptCutText=1",
            "-AcceptSetDesktopSize=1",
            "-desktop",
            "browser",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(stdio_from_log(stderr_log))
        .spawn()
        .map_err(|e| {
            let _ = fs::remove_file(&xauth);
            format!("start Xvnc: {e}")
        })?;
    let x11_sock = PathBuf::from(format!("/tmp/.X11-unix/X{display}"));
    let deadline = Instant::now() + DISPLAY_WAIT;
    let mut ready = false;
    while Instant::now() < deadline {
        if xvnc_ready(&x11_sock, &view_sock) {
            ready = true;
            break;
        }
        if let Ok(Some(status)) = xvnc.try_wait() {
            let _ = fs::remove_file(&xauth);
            return Err(format!("Xvnc exited early ({status})"));
        }
        thread::sleep(Duration::from_millis(25));
    }
    if !ready {
        terminate_child(&mut xvnc, AUX_CLOSE_GRACE);
        let _ = fs::remove_file(&xauth);
        let _ = fs::remove_file(&view_sock);
        return Err("Xvnc did not become ready on X11/view.sock".into());
    }
    let _ = fs::set_permissions(&view_sock, fs::Permissions::from_mode(0o600));
    Ok((display, xauth, xvnc))
}
