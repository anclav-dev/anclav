//! Userspace Camoufox + `Xvnc` controller for `DirectHost` VPS profiles (ADR 0032).
//!
//! Runs strictly as the non-root VPS user with zero KVM and zero root privileges:
//! - Starts `Xvnc :<n>` bound to `<run>/view.sock` (mode `0600`, `-AlwaysShared`,
//!   `-SendCutText=1`, `-AcceptCutText=1`) so the desktop WebSocket viewer and
//!   `anclav mcp browser` work identically to microVM profiles.
//! - Starts optional `openbox` (borderless maximized) + userspace `camoufox` from
//!   `~/.local/share/anclav/browser/camoufox` (or `/opt/browser/camoufox` / `PATH`).

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use anclav_domain::{
    AddonAnswer, AddonAsk, BROWSER_DATA_DIR, BrowserFault, BrowserPage, DataAnswer, DataAsk, DataRefusal,
};
use anclav_guest_protocol::{BrowserCommand, BrowserState};
use anclav_vmm_protocol::VIEW_SOCKET;

use crate::direct_browser_addons::DirectAddons;
use crate::direct_browser_data::{clear_data, export_cookies, import_cookies};

const BROWSER_CACHE_REL: &str = ".local/share/anclav/browser/camoufox";
const DISPLAY_WAIT: Duration = Duration::from_secs(5);
const OPENBOX_RC: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<openbox_config xmlns="http://openbox.org/3.4/rc">
  <theme><keepBorder>no</keepBorder></theme>
  <desktops><number>1</number><firstdesk>1</firstdesk></desktops>
  <applications><application type="normal"><decor>no</decor><maximized>yes</maximized></application></applications>
</openbox_config>
"#;

struct RunningBrowser {
    display: u8,
    xvnc: Child,
    wm: Option<Child>,
    fox: Child,
}

/// Manages the userspace browser lifecycle for one `DirectHost` VPS workspace.
pub(crate) struct DirectBrowser {
    home: PathBuf,
    run_dir: PathBuf,
    running: Option<RunningBrowser>,
    run_seq: u32,
    opened: u32,
    last_error: Option<(String, BrowserFault)>,
    addons: DirectAddons,
}

impl DirectBrowser {
    pub(crate) fn new(home: PathBuf, run_dir: PathBuf) -> Self {
        Self {
            home,
            run_dir,
            running: None,
            run_seq: 0,
            opened: 0,
            last_error: None,
            addons: DirectAddons::default(),
        }
    }

    pub(crate) fn state(&mut self) -> BrowserState {
        self.reap_if_exited();
        if self.running.is_some() {
            return BrowserState::Running {
                opened: self.opened,
                run: self.run_seq,
            };
        }
        if let Some((err, why)) = &self.last_error {
            return BrowserState::Failed {
                error: err.clone(),
                why: *why,
            };
        }
        BrowserState::Stopped
    }

    pub(crate) fn handle(&mut self, command: BrowserCommand) {
        match command {
            BrowserCommand::Close => self.close(),
            BrowserCommand::Open {
                config,
                screen,
                url,
                prefs,
                udp,
                ..
            } => {
                let target = url.as_ref().map(|p| match p {
                    BrowserPage::Web(u) => u.as_str(),
                    BrowserPage::Check => "about:blank",
                });
                self.open(&config, screen, target, &prefs, udp);
            }
        }
    }

    pub(crate) fn close(&mut self) {
        if let Some(mut r) = self.running.take() {
            let _ = r.fox.kill();
            let _ = r.fox.wait();
            if let Some(mut wm) = r.wm {
                let _ = wm.kill();
                let _ = wm.wait();
            }
            let _ = r.xvnc.kill();
            let _ = r.xvnc.wait();
        }
        let _ = fs::remove_file(self.run_dir.join(VIEW_SOCKET));
    }

    pub(crate) fn handle_data(&mut self, ask: DataAsk) -> Result<DataAnswer, DataRefusal> {
        self.reap_if_exited();
        let profile_dir = self.home.join(BROWSER_DATA_DIR);
        if matches!(ask, DataAsk::ExportCookies) {
            return export_cookies(&profile_dir, &self.run_dir);
        }
        if self.running.is_some() {
            return Err(DataRefusal::BrowserRunning);
        }
        match ask {
            DataAsk::Clear { kinds } => Ok(clear_data(&profile_dir, &kinds)),
            DataAsk::ImportCookies { cookies } => import_cookies(&profile_dir, &cookies),
            DataAsk::ExportCookies => export_cookies(&profile_dir, &self.run_dir),
        }
    }

    pub(crate) fn handle_addon(&mut self, ask: AddonAsk) -> Result<AddonAnswer, DataRefusal> {
        self.reap_if_exited();
        if self.running.is_some() {
            return Err(DataRefusal::BrowserRunning);
        }
        self.addons.handle(&self.home, ask)
    }

    fn open(&mut self, config: &str, screen: (u16, u16), url: Option<&str>, prefs: &str, udp: bool) {
        self.reap_if_exited();
        let camoufox = find_camoufox(&self.home);
        let has_xvnc = command_exists("Xvnc");
        let Some(camoufox) = camoufox else {
            self.last_error = Some((missing_setup_hint(false, has_xvnc), BrowserFault::NotInstalled));
            return;
        };
        if let Some(r) = &self.running {
            if let Some(target) = url {
                let profile_dir = self.home.join(BROWSER_DATA_DIR);
                let _ = Command::new(&camoufox)
                    .env("DISPLAY", format!(":{}", r.display))
                    .arg("--profile")
                    .arg(&profile_dir)
                    .arg("--new-tab")
                    .arg(target)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn();
                self.opened = self.opened.saturating_add(1);
            }
            return;
        }
        if !has_xvnc {
            self.last_error = Some((missing_setup_hint(true, false), BrowserFault::NotInstalled));
            return;
        }
        let (display, xvnc) = match spawn_xvnc(&self.run_dir, screen) {
            Ok(pair) => pair,
            Err(msg) => {
                self.last_error = Some((msg, BrowserFault::Failed));
                return;
            }
        };

        let wm = spawn_openbox(&self.run_dir, display);
        let profile_dir = self.home.join(BROWSER_DATA_DIR);
        let _ = fs::create_dir_all(&profile_dir);
        write_user_js(&profile_dir, prefs, udp);

        let mut fox_cmd = Command::new(&camoufox);
        fox_cmd
            .env("DISPLAY", format!(":{display}"))
            .env("CAMOU_CONFIG", config)
            .env("MOZ_DISABLE_CONTENT_SANDBOX", "0")
            .env("MOZ_ENABLE_WAYLAND", "0")
            .arg("--profile")
            .arg(&profile_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(target) = url {
            fox_cmd.arg(target);
        }
        match fox_cmd.spawn() {
            Ok(fox) => {
                self.run_seq = self.run_seq.saturating_add(1);
                if url.is_some() {
                    self.opened = self.opened.saturating_add(1);
                }
                self.last_error = None;
                self.running = Some(RunningBrowser {
                    display,
                    xvnc,
                    wm,
                    fox,
                });
            }
            Err(e) => {
                let mut xvnc = xvnc;
                let _ = xvnc.kill();
                let _ = xvnc.wait();
                if let Some(mut w) = wm {
                    let _ = w.kill();
                    let _ = w.wait();
                }
                self.last_error = Some((format!("start camoufox: {e}"), BrowserFault::Failed));
            }
        }
    }

    fn reap_if_exited(&mut self) {
        let exited = self
            .running
            .as_mut()
            .is_some_and(|r| r.fox.try_wait().ok().flatten().is_some());
        if exited {
            self.close();
        }
    }
}

fn spawn_xvnc(run_dir: &Path, screen: (u16, u16)) -> Result<(u8, Child), String> {
    if !command_exists("Xvnc") {
        return Err("Xvnc not found on VPS (install tigervnc-standalone-server)".into());
    }
    let view_sock = run_dir.join(VIEW_SOCKET);
    let _ = fs::remove_file(&view_sock);
    let display = pick_display();
    let geom = format!("{}x{}", screen.0.max(640), screen.1.max(480));
    let mut xvnc = Command::new("Xvnc")
        .arg(format!(":{display}"))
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
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("start Xvnc: {e}"))?;
    let deadline = Instant::now() + DISPLAY_WAIT;
    while !view_sock.exists() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(25));
    }
    if !view_sock.exists() {
        let _ = xvnc.kill();
        let _ = xvnc.wait();
        return Err("Xvnc did not create view.sock".into());
    }
    let _ = fs::set_permissions(&view_sock, fs::Permissions::from_mode(0o600));
    Ok((display, xvnc))
}

fn find_camoufox(home: &Path) -> Option<PathBuf> {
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

fn command_exists(name: &str) -> bool {
    Command::new("sh")
        .args(["-c", "command -v \"$1\" >/dev/null 2>&1", "--", name])
        .status()
        .is_ok_and(|s| s.success())
}

fn pick_display() -> u8 {
    for d in 1..=9u8 {
        if !Path::new(&format!("/tmp/.X{d}-lock")).exists() {
            return d;
        }
    }
    1
}

fn spawn_openbox(run_dir: &Path, display: u8) -> Option<Child> {
    if !command_exists("openbox") {
        return None;
    }
    let rc = run_dir.join("openbox-rc.xml");
    let _ = fs::write(&rc, OPENBOX_RC);
    Command::new("openbox")
        .env("DISPLAY", format!(":{display}"))
        .arg("--config-file")
        .arg(&rc)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()
}

fn write_user_js(profile_dir: &Path, prefs: &str, udp: bool) {
    let mut body = String::from(prefs);
    if !body.ends_with('\n') && !body.is_empty() {
        body.push('\n');
    }
    body.push_str(if udp {
        "user_pref(\"network.http.http3.enabled\", true);\n"
    } else {
        "user_pref(\"network.http.http3.enabled\", false);\n"
    });
    let _ = fs::write(profile_dir.join("user.js"), body);
}

fn missing_setup_hint(has_camoufox: bool, has_xvnc: bool) -> String {
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        _ => "x86_64",
    };
    let apt = "sudo apt-get update && sudo apt-get install -y tigervnc-standalone-server openbox sqlite3 unzip curl";
    let fox = format!(
        "mkdir -p ~/.local/share/anclav/browser && curl -fsSL https://github.com/daijro/camoufox/releases/latest/download/camoufox-lin.{arch}.zip -o /tmp/camoufox.zip && unzip -oq /tmp/camoufox.zip -d ~/.local/share/anclav/browser && rm -f /tmp/camoufox.zip"
    );
    match (has_camoufox, has_xvnc) {
        (false, false) => {
            format!("Camoufox and Xvnc are not installed on this VPS. Run in Terminal:\n{apt} && {fox}")
        }
        (false, true) => format!("Camoufox is not installed on this VPS. Run in Terminal:\n{fox}"),
        (true, false) => format!("Xvnc is not installed on this VPS. Run in Terminal:\n{apt}"),
        (true, true) => "Browser is unavailable on this VPS.".to_owned(),
    }
}
