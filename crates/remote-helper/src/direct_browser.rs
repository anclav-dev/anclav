//! Userspace Camoufox + `Xvnc` controller for `DirectHost` VPS profiles (ADR 0032).
//!
//! Runs strictly as the non-root VPS user with zero KVM and zero root privileges:
//! - Generates a per-launch `0o600` `MIT-MAGIC-COOKIE-1` `.Xauthority` file inside
//!   `run_dir` and passes `-auth` to `Xvnc` + `XAUTHORITY` to `openbox`/`camoufox`.
//! - Binds `Xvnc :<n>` (`1..=63`) to `<run>/view.sock` (`0o600`, `-AlwaysShared`).
//! - Prepends hardened base privacy prefs in `user.js` and ends it with the way out:
//!   every connection through `direct_egress`'s socket, which reaches public
//!   addresses only (never the server's own services, its networks or the cloud
//!   metadata service).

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
use rustix::process::{Pid, Signal, kill_process};

use crate::direct_browser_addons::DirectAddons;
use crate::direct_browser_data::{clear_data, export_cookies, import_cookies};
use crate::direct_browser_jail::{self as jail, Jail};
use crate::direct_browser_setup::missing_setup_hint;
use crate::direct_browser_x11::{
    command_exists, find_camoufox, pick_display, spawn_openbox, write_tab_sleeper, write_user_js,
    write_xauthority,
};
use crate::direct_egress::EGRESS_SOCKET;
use crate::machine::private_dir;

const XAUTH_FILE: &str = ".Xauthority";
const DISPLAY_WAIT: Duration = Duration::from_secs(5);
const FOX_CLOSE_GRACE: Duration = Duration::from_millis(4000);
const AUX_CLOSE_GRACE: Duration = Duration::from_millis(500);

struct RunningBrowser {
    jail: Jail,
    display: u8,
    xauth: PathBuf,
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

    pub(crate) fn is_running(&mut self) -> bool {
        self.reap_if_exited();
        self.running.is_some()
    }

    pub(crate) fn state(&mut self) -> BrowserState {
        self.reap_if_exited();
        if self.running.is_some() {
            // Without a machine there is no namespace to limit it in (ADR 0031).
            return BrowserState::Running {
                opened: self.opened,
                run: self.run_seq,
                limited: false,
                dialog: false,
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
                // The browser has no UDP: its only way out is a TCP proxy (W32-06).
                udp: _,
                tab_discard_minutes,
                ..
            } => {
                let target = url.as_ref().map(|p| match p {
                    BrowserPage::Web(u) => u.as_str(),
                    BrowserPage::Check => "about:blank",
                });
                self.open(&config, screen, target, &prefs, tab_discard_minutes);
            }
        }
    }

    pub(crate) fn close(&mut self) {
        if let Some(mut r) = self.running.take() {
            r.jail.ask_to_quit(r.fox.id());
            terminate_child(&mut r.fox, FOX_CLOSE_GRACE);
            if let Some(mut wm) = r.wm {
                terminate_child(&mut wm, AUX_CLOSE_GRACE);
            }
            terminate_child(&mut r.xvnc, AUX_CLOSE_GRACE);
            let _ = fs::remove_file(&r.xauth);
        }
        let _ = fs::remove_file(self.run_dir.join(VIEW_SOCKET));
        let _ = fs::remove_file(self.run_dir.join(XAUTH_FILE));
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

    fn open(
        &mut self,
        config: &str,
        screen: (u16, u16),
        url: Option<&str>,
        prefs: &str,
        tab_discard_minutes: u32,
    ) {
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
                // Jailed too: should it start a browser of its own, that one has no
                // network outside the egress socket either.
                if let Ok(mut child) = r
                    .jail
                    .command(&camoufox)
                    .env("DISPLAY", format!(":{}", r.display))
                    .env("XAUTHORITY", &r.xauth)
                    .arg("--profile")
                    .arg(&profile_dir)
                    .arg("--new-tab")
                    .arg(target)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                {
                    thread::spawn(move || {
                        let _ = child.wait();
                    });
                }
                self.opened = self.opened.saturating_add(1);
            }
            return;
        }
        if !has_xvnc {
            self.last_error = Some((missing_setup_hint(true, false), BrowserFault::NotInstalled));
            return;
        }
        let profile_dir = self.home.join(BROWSER_DATA_DIR);
        if let Err(e) = private_dir(&profile_dir) {
            self.last_error = Some((format!("create browser profile dir: {e}"), BrowserFault::Failed));
            return;
        }
        let Some(jail) = self.confine(&profile_dir, prefs, tab_discard_minutes) else {
            return;
        };
        let (display, xauth, mut xvnc) = match spawn_xvnc(&self.run_dir, screen) {
            Ok(triple) => triple,
            Err(msg) => {
                self.last_error = Some((msg, BrowserFault::Failed));
                return;
            }
        };

        let mut wm = spawn_openbox(&self.run_dir, display, &xauth);
        let mut fox_cmd = jail.command(&camoufox);
        fox_cmd
            .env("DISPLAY", format!(":{display}"))
            .env("XAUTHORITY", &xauth)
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
                    jail,
                    display,
                    xauth,
                    xvnc,
                    wm,
                    fox,
                });
            }
            Err(e) => {
                if let Some(mut w) = wm.take() {
                    terminate_child(&mut w, AUX_CLOSE_GRACE);
                }
                terminate_child(&mut xvnc, AUX_CLOSE_GRACE);
                let _ = fs::remove_file(&xauth);
                self.last_error = Some((format!("start camoufox: {e}"), BrowserFault::Failed));
            }
        }
    }

    /// The browser's jail, with its preferences written. Fail closed: without its
    /// way-out preferences, or without a network namespace of its own, the
    /// browser does not start (W32-06); `last_error` says why.
    fn confine(&mut self, profile_dir: &Path, prefs: &str, tab_discard_minutes: u32) -> Option<Jail> {
        let jail = match jail::find() {
            Ok(jail) => jail,
            Err(why) => {
                self.last_error = Some((why.to_owned(), BrowserFault::NotInstalled));
                return None;
            }
        };
        write_tab_sleeper(&self.home, profile_dir, tab_discard_minutes);
        let egress = self.run_dir.join(EGRESS_SOCKET);
        if let Err(e) = write_user_js(profile_dir, prefs, tab_discard_minutes > 0, &egress) {
            self.last_error = Some((
                format!("write the browser's preferences: {e}"),
                BrowserFault::Failed,
            ));
            return None;
        }
        Some(jail)
    }

    fn reap_if_exited(&mut self) {
        let mut should_close = false;
        if let Some(r) = self.running.as_mut() {
            if let Some(wm) = r.wm.as_mut()
                && wm.try_wait().ok().flatten().is_some()
            {
                r.wm = None;
            }
            let fox_done = r.fox.try_wait().ok().flatten().is_some();
            let xvnc_done = r.xvnc.try_wait().ok().flatten().is_some();
            should_close = fox_done || xvnc_done;
        }
        if should_close {
            self.close();
        }
    }
}

impl Drop for DirectBrowser {
    fn drop(&mut self) {
        self.close();
    }
}

fn terminate_child(child: &mut Child, grace: Duration) {
    if child.try_wait().ok().flatten().is_some() {
        return;
    }
    if let Ok(raw) = i32::try_from(child.id())
        && let Some(pid) = Pid::from_raw(raw)
    {
        let _ = kill_process(pid, Signal::TERM);
        let deadline = Instant::now() + grace;
        while Instant::now() < deadline {
            if child.try_wait().ok().flatten().is_some() {
                return;
            }
            thread::sleep(Duration::from_millis(25));
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn spawn_xvnc(run_dir: &Path, screen: (u16, u16)) -> Result<(u8, PathBuf, Child), String> {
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
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| {
            let _ = fs::remove_file(&xauth);
            format!("start Xvnc: {e}")
        })?;
    let deadline = Instant::now() + DISPLAY_WAIT;
    while !view_sock.exists() && Instant::now() < deadline {
        if let Ok(Some(status)) = xvnc.try_wait() {
            let _ = fs::remove_file(&xauth);
            return Err(format!("Xvnc exited early ({status})"));
        }
        thread::sleep(Duration::from_millis(25));
    }
    if !view_sock.exists() {
        terminate_child(&mut xvnc, AUX_CLOSE_GRACE);
        let _ = fs::remove_file(&xauth);
        return Err("Xvnc did not create view.sock".into());
    }
    let _ = fs::set_permissions(&view_sock, fs::Permissions::from_mode(0o600));
    Ok((display, xauth, xvnc))
}
