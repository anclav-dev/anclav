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
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use anclav_domain::{
    AddonAnswer, AddonAsk, BROWSER_DATA_DIR, BrowserFault, BrowserPage, DataAnswer, DataAsk, DataRefusal,
};
use anclav_guest_protocol::{BrowserCommand, BrowserState};
use anclav_vmm_protocol::VIEW_SOCKET;

use crate::direct_browser_addons::DirectAddons;
use crate::direct_browser_data::{clear_data, export_cookies, import_cookies};
use crate::direct_browser_jail::{self as jail, Jail, RunningBrowser, terminate_child, wait_startup};
use crate::direct_browser_setup::{DepsProbe, missing_setup_hint};
use crate::direct_browser_x11::{
    AUX_CLOSE_GRACE, XAUTH_FILE, command_exists, find_camoufox, open_browser_log, spawn_openbox, spawn_xvnc,
    stdio_from_log, with_browser_log, write_tab_sleeper, write_user_js,
};
use crate::direct_egress::EGRESS_SOCKET;
use crate::machine::private_dir;

const FOX_CLOSE_GRACE: Duration = Duration::from_millis(4000);

fn build_fox_command(jail: Jail, camoufox: &Path, display: u8, xauth: &Path, profile_dir: &Path) -> Command {
    let mut cmd = jail.command(camoufox);
    cmd.env("DISPLAY", format!(":{display}"))
        .env("XAUTHORITY", xauth)
        .env_remove("MOZ_DISABLE_CONTENT_SANDBOX")
        .arg("--profile")
        .arg(profile_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    cmd
}

/// Manages the userspace browser lifecycle for one `DirectHost` VPS workspace.
pub(crate) struct DirectBrowser {
    home: PathBuf,
    run_dir: PathBuf,
    running: Option<RunningBrowser>,
    run_seq: u32,
    opened: u32,
    last_error: Option<(String, BrowserFault)>,
    closed_unused: Option<Duration>,
    deps: DepsProbe,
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
            closed_unused: None,
            deps: DepsProbe::default(),
            addons: DirectAddons::default(),
        }
    }

    pub(crate) fn closed_unused_ms(&self) -> Option<u64> {
        self.closed_unused
            .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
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
        if let Some(hint) = self.deps.missing(&self.home) {
            return BrowserState::Failed {
                error: hint,
                why: BrowserFault::NotInstalled,
            };
        }
        if matches!(self.last_error, Some((_, BrowserFault::NotInstalled))) {
            self.last_error = None;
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
        self.closed_unused = None;
        if let Some(r) = self.running.take() {
            r.shutdown(FOX_CLOSE_GRACE, AUX_CLOSE_GRACE);
        }
        let _ = fs::remove_file(self.run_dir.join(VIEW_SOCKET));
        let _ = fs::remove_file(self.run_dir.join(XAUTH_FILE));
    }

    pub(crate) fn close_unused(&mut self, unused: Duration) {
        self.close();
        self.closed_unused = Some(unused);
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
            DataAsk::Clear { kinds } => clear_data(&profile_dir, &kinds),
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

    fn open_new_tab(&mut self, camoufox: &Path, target: &str) {
        let Some(r) = &self.running else { return };
        // Jailed too: should it start a browser of its own, that one has no
        // network outside the egress socket either.
        let mut cmd = build_fox_command(
            r.jail,
            camoufox,
            r.display,
            &r.xauth,
            &self.home.join(BROWSER_DATA_DIR),
        );
        if let Ok(mut child) = cmd.args(["--new-tab", target]).stderr(Stdio::null()).spawn() {
            thread::spawn(move || {
                let _ = child.wait();
            });
        }
        self.opened = self.opened.saturating_add(1);
    }

    fn open(
        &mut self,
        config: &str,
        screen: (u16, u16),
        url: Option<&str>,
        prefs: &str,
        tab_discard_minutes: u32,
    ) {
        self.closed_unused = None;
        self.reap_if_exited();
        if self.running.is_some() {
            if let Some(target) = url
                && let Some(camoufox) = find_camoufox(&self.home)
            {
                self.open_new_tab(&camoufox, target);
            }
            return;
        }
        if let Some(hint) = self.deps.missing(&self.home) {
            self.last_error = Some((hint, BrowserFault::NotInstalled));
            return;
        }
        let Some(camoufox) = find_camoufox(&self.home) else {
            let hint = missing_setup_hint(false, command_exists("Xvnc"));
            self.deps.record(Some(hint.clone()));
            self.last_error = Some((hint, BrowserFault::NotInstalled));
            return;
        };
        let profile_dir = self.home.join(BROWSER_DATA_DIR);
        if let Err(e) = private_dir(&profile_dir) {
            self.last_error = Some((format!("create browser profile dir: {e}"), BrowserFault::Failed));
            return;
        }
        let Some(jail) = self.confine(&profile_dir, prefs, tab_discard_minutes) else {
            return;
        };
        let log = open_browser_log(&self.run_dir);
        let (display, xauth, mut xvnc) = match spawn_xvnc(&self.run_dir, screen, log.as_ref()) {
            Ok(triple) => triple,
            Err(msg) => {
                self.last_error = Some((with_browser_log(&self.run_dir, msg), BrowserFault::Failed));
                return;
            }
        };

        let mut wm = spawn_openbox(&self.run_dir, display, &xauth);
        let mut fox_cmd = build_fox_command(jail, &camoufox, display, &xauth, &profile_dir);
        fox_cmd
            .env("CAMOU_CONFIG", config)
            .env("MOZ_ENABLE_WAYLAND", "0")
            .stderr(stdio_from_log(log.as_ref()));
        if let Some(target) = url {
            fox_cmd.arg(target);
        }
        let spawned = fox_cmd.spawn();
        drop(log);
        match spawned {
            Ok(fox) => {
                let mut proc = RunningBrowser {
                    jail,
                    display,
                    xauth,
                    xvnc,
                    wm,
                    fox,
                };
                if let Err(msg) = wait_startup(&mut proc.fox, &mut proc.xvnc) {
                    self.last_error = Some((with_browser_log(&self.run_dir, msg), BrowserFault::Failed));
                    proc.shutdown(AUX_CLOSE_GRACE, AUX_CLOSE_GRACE);
                    let _ = fs::remove_file(self.run_dir.join(VIEW_SOCKET));
                    return;
                }
                self.run_seq = self.run_seq.saturating_add(1);
                if url.is_some() {
                    self.opened = self.opened.saturating_add(1);
                }
                self.last_error = None;
                self.running = Some(proc);
            }
            Err(e) => {
                let msg = with_browser_log(&self.run_dir, format!("start camoufox: {e}"));
                self.last_error = Some((msg, BrowserFault::Failed));
                if let Some(mut w) = wm.take() {
                    terminate_child(&mut w, AUX_CLOSE_GRACE);
                }
                terminate_child(&mut xvnc, AUX_CLOSE_GRACE);
                let _ = fs::remove_file(&xauth);
                let _ = fs::remove_file(self.run_dir.join(VIEW_SOCKET));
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
                let hint = why.to_owned();
                self.deps.record(Some(hint.clone()));
                self.last_error = Some((hint, BrowserFault::NotInstalled));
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
        let Some((exited, failure)) = self.running.as_mut().map(RunningBrowser::reap) else {
            return;
        };
        if let Some(msg) = failure {
            self.last_error = Some((with_browser_log(&self.run_dir, msg), BrowserFault::Failed));
        }
        if exited {
            self.close();
        }
    }
}

impl Drop for DirectBrowser {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
#[path = "direct_browser_tests.rs"]
mod tests;
