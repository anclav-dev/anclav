//! Starting, watching and stopping a browser run (ADR 0009): spawns the
//! mount namespace with the profile's user, tracks readiness and startup
//! timeout, and shuts the process group down cleanly on close.

use std::fs;
use std::io::{BufRead, BufReader};
use std::os::unix::fs::{PermissionsExt, chown};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::Ordering;
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

use anclav_domain::{BrowserFault, BrowserPage, TAB_SLEEPER_USER_CHROME_PREF};
use anclav_guest_protocol::{BrowserCommand, BrowserState};
use anyhow::{Context, Result, bail};

use super::{ASK_LIMIT, Browser, QUIT_LIMIT, Run, START_LIMIT};
use crate::browser_fit::FIT_DISPLAY_ARG;
use crate::browser_layer::{self, mount_layer};
use crate::browser_outcome::{ended_how, last_lines};
use crate::browser_override;
use crate::browser_plan::{
    CHECK_FILE, CHECK_URL, OPENBOX_RC, OPENBOX_RC_XML, PROFILE_SUBDIR, READY_LINE, SCRIPT, VIEW_DIR,
    VIEW_SOCKET, http3_pref, script_args,
};
use crate::system::cmd;
use crate::work::{Deadline, TimedOut, kill_group};
use crate::{browser_cache, browser_check, browser_profile, browser_screen};

/// A browser asked to close has ended well within this; a start waits for it.
const CLOSE_LIMIT: Duration = Duration::from_secs(10);
/// Starts a browser mount namespace with `SCRIPT`.
const UNSHARE: [&str; 8] = [
    "--mount",
    "--propagation",
    "private",
    "--",
    "sh",
    "-c",
    SCRIPT,
    "sh",
];
const OVERRIDE_PREPARE_LIMIT: Duration = Duration::from_secs(120);

impl Browser {
    pub(super) fn open(self: &Arc<Self>, command: BrowserCommand, deadline: &Deadline) -> Result<()> {
        let BrowserCommand::Open {
            config,
            screen,
            url,
            prefs,
            fonts: system,
            font_disk,
            udp,
            tab_discard_minutes,
        } = command
        else {
            return Ok(());
        };
        let chrome_pref = if tab_discard_minutes > 0
            && !prefs.contains("toolkit.legacyUserProfileCustomizations.stylesheets")
        {
            TAB_SLEEPER_USER_CHROME_PREF
        } else {
            ""
        };
        let prefs = format!("{}{chrome_pref}{prefs}", http3_pref(udp));
        let (config, url) = (config.as_str(), url.as_ref());
        // Wait for an in-flight close before starting fresh.
        let limit = deadline.left()?.min(CLOSE_LIMIT);
        let (run, waited) = self
            .changed
            .wait_timeout_while(self.run(), limit, |r| r.as_ref().is_some_and(|r| r.stopping))
            .unwrap_or_else(PoisonError::into_inner);
        if waited.timed_out() {
            deadline.left()?;
            bail!("the browser did not close");
        }
        if let Some(r) = run.as_ref() {
            let started = r.config.clone();
            drop(run);
            return url.map_or(Ok(()), |u| self.page(target(u, &started)?).map(drop));
        }
        drop(run);
        mount_layer(deadline).context("the browser's layer")?;
        self.prepare(&prefs, tab_discard_minutes)
            .context("the browser's folders")?;
        let ov_dir = browser_override::prepare_override(&Deadline::after(OVERRIDE_PREPARE_LIMIT))
            .context("the browser's update")?;
        let fonts = browser_layer::fonts(system, font_disk, ov_dir.as_deref(), &Deadline::after(ASK_LIMIT))
            .context("the browser's fonts")?;
        let page = url.map(|u| target(u, config)).transpose()?;
        let home = self.home.to_string_lossy().into_owned();
        let ov = ov_dir.as_deref().and_then(Path::to_str);
        let args = script_args(&self.user, &home, screen, config, &fonts, ov, page.as_deref());
        let child = Command::new("unshare")
            .args(UNSHARE)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()
            .context("start the browser")?;
        let (pid, id) = (child.id(), self.runs.fetch_add(1, Ordering::Relaxed) + 1);
        let fit = self.spawn_fit_watcher();
        let fit_pid = fit.pid();
        *self.run() = Some(Run {
            pid,
            id,
            fit_pid,
            ready: false,
            waiting: Vec::new(),
            stopping: false,
            timed_out: false,
            config: config.to_owned(),
        });
        eprintln!("guest-agent: browser run {id}: started");
        self.watch_run(id, pid, child, fit)
    }

    /// Spawns the start-timeout, readiness, and exit-watcher threads for run `id`.
    fn watch_run(self: &Arc<Self>, id: u32, pid: u32, child: Child, mut fit: FitGuard) -> Result<()> {
        let mut child = ChildGuard::new(pid, child);
        let me = Arc::clone(self);
        if let Err(e) = std::thread::Builder::new()
            .name("browser-start".into())
            .spawn(move || me.end_if_not_ready(id, pid))
        {
            self.run().take();
            self.changed.notify_all();
            fit.stop();
            return Err(e.into());
        }
        // The script says once, on its output, that the browser takes pages.
        if let Some(out) = child.take_stdout() {
            let me = Arc::clone(self);
            if let Err(e) = std::thread::Builder::new()
                .name("browser-ready".into())
                .spawn(move || {
                    if BufReader::new(out)
                        .lines()
                        .map_while(Result::ok)
                        .any(|l| l == READY_LINE)
                    {
                        me.ready();
                    }
                })
            {
                self.run().take();
                self.changed.notify_all();
                fit.stop();
                return Err(e.into());
            }
        }
        crate::reclaim::set_browser_active(true);
        let me = Arc::clone(self);
        // `child` and `fit` are owned by Drop guards; if `spawn` returns `Err`, the
        // closure drops immediately, killing and reaping both the browser group and `fit`.
        if let Err(e) = std::thread::Builder::new().name("browser".into()).spawn(move || {
            if let Some(child) = child.into_inner() {
                me.ended(id, child, fit);
            }
        }) {
            self.run().take();
            self.changed.notify_all();
            crate::reclaim::set_browser_active(false);
            return Err(e.into());
        }
        Ok(())
    }

    /// Spawns the unprivileged X11 fit watcher (`fit-display`) as the profile user.
    fn spawn_fit_watcher(&self) -> FitGuard {
        let exe = match std::env::current_exe() {
            Ok(p) => p,
            Err(e) => {
                eprintln!("guest-agent: fit watcher binary: {e:#}");
                return FitGuard(None);
            }
        };
        match Command::new("setpriv")
            .args([
                format!("--reuid={}", self.uid),
                format!("--regid={}", self.gid),
                "--clear-groups".to_owned(),
                "--no-new-privs".to_owned(),
                "--".to_owned(),
            ])
            .arg(exe)
            .arg(FIT_DISPLAY_ARG)
            .env_clear()
            .env("HOME", &self.home)
            .env("PATH", "/usr/bin:/bin")
            .current_dir("/")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(child) => FitGuard(Some(child)),
            Err(e) => {
                eprintln!("guest-agent: spawn fit watcher: {e:#}");
                FitGuard(None)
            }
        }
    }

    /// Waits for the run `id` to end and tells how: a failure with the browser's
    /// last lines of errors, to the host and the journal.
    fn ended(&self, id: u32, mut child: Child, mut fit: FitGuard) {
        let said = child.stderr.take().map(last_lines).unwrap_or_default();
        let status = child.wait();
        // Clear `self.run()` (and `fit_pid`) before killing/reaping `fit`, so a
        // concurrent `close()` can never signal an already-reaped PID.
        let timed_out = self.run().take().is_some_and(|r| r.timed_out);
        fit.stop();
        self.changed.notify_all();
        let words = if said.is_empty() {
            "it stopped without a word".to_owned()
        } else {
            said.join("\n")
        };
        let state = match status {
            _ if timed_out => BrowserState::Failed {
                error: format!("{}\n{words}", TimedOut { limit: START_LIMIT }),
                why: BrowserFault::TimedOut,
            },
            Ok(s) if s.success() || s.code().is_none() => BrowserState::Stopped,
            _ => BrowserState::Failed {
                error: words,
                why: BrowserFault::Failed,
            },
        };
        eprintln!("guest-agent: browser run {id}: ended ({})", ended_how(&state));
        if matches!(state, BrowserState::Failed { .. }) {
            for line in &said {
                eprintln!("guest-agent: browser run {id} said: {line}");
            }
        }
        (self.report)(state);
        crate::reclaim::set_browser_active(false);
        crate::reclaim::soon();
    }

    /// Closes the browser as the person would, so it keeps what it holds
    /// (`browser_screen`); one that has no screen yet, or does not end within
    /// [`QUIT_LIMIT`], is ended with its display server: the whole process
    /// group. One that is not running is closed already, and the host hears so.
    /// Waits up to `wait` for it to end.
    pub fn close(self: &Arc<Self>, wait: Duration) {
        let run = self.run().as_mut().map(|r| {
            r.stopping = true;
            (r.pid, r.id, r.fit_pid.take())
        });
        let Some((pid, id, fit_pid)) = run else {
            (self.report)(BrowserState::Stopped);
            return;
        };
        if let Some(fpid) = fit_pid {
            let _ = cmd("kill", &["-TERM", "--", &fpid.to_string()]);
        }
        let end = move || {
            let _ = cmd("kill", &["-TERM", "--", &format!("-{pid}")]);
        };
        if let Err(e) = browser_screen::quit(Path::new(VIEW_SOCKET)) {
            eprintln!("guest-agent: quit the browser: {e:#}");
            end();
        } else {
            let me = Arc::clone(self);
            let _ = std::thread::Builder::new()
                .name("browser-quit".into())
                .spawn(move || {
                    if !me.ended_within(id, QUIT_LIMIT) {
                        end();
                    }
                });
        }
        self.ended_within(id, wait);
    }

    /// Whether the run `id` ended (now or within `limit`).
    fn ended_within(&self, id: u32, limit: Duration) -> bool {
        let (_run, waited) = self
            .changed
            .wait_timeout_while(self.run(), limit, |r| r.as_ref().is_some_and(|r| r.id == id))
            .unwrap_or_else(PoisonError::into_inner);
        !waited.timed_out()
    }

    /// Ends the run `id` (its process group: SIGKILL ends a stopped browser
    /// too) when it neither takes pages nor ends within [`START_LIMIT`]: a
    /// browser that hangs as it starts would show nothing, forever. It has
    /// nothing to save yet.
    fn end_if_not_ready(&self, id: u32, pid: u32) {
        let started = Instant::now();
        let hangs = |r: &Option<Run>| r.as_ref().is_some_and(|r| r.id == id && !r.ready && !r.stopping);
        let (mut run, _) = self
            .changed
            .wait_timeout_while(self.run(), START_LIMIT, |r| hangs(r))
            .unwrap_or_else(PoisonError::into_inner);
        if !hangs(&run) {
            return;
        }
        if let Some(r) = run.as_mut() {
            r.timed_out = true;
            r.stopping = true;
        }
        drop(run);
        eprintln!(
            "guest-agent: browser run {id}: took no pages within {:.0} s, ended",
            started.elapsed().as_secs_f32()
        );
        kill_group(pid);
    }

    /// The screen's folder (only the user and root) and the browser's profile
    /// with the persona's preferences, without the answers an earlier run
    /// filed to its POST requests.
    fn prepare(&self, prefs: &str, tab_discard_minutes: u32) -> Result<()> {
        fs::create_dir_all(VIEW_DIR)?;
        chown(VIEW_DIR, Some(self.uid), Some(self.gid))?;
        fs::set_permissions(VIEW_DIR, fs::Permissions::from_mode(0o700))?;
        fs::write(OPENBOX_RC, OPENBOX_RC_XML)?;
        chown(OPENBOX_RC, Some(self.uid), Some(self.gid))?;
        fs::set_permissions(OPENBOX_RC, fs::Permissions::from_mode(0o644))?;
        browser_profile::prepare(&self.home, self.uid, self.gid, prefs)?;
        browser_profile::prepare_tab_sleeper(&self.home, self.uid, self.gid, tab_discard_minutes)?;
        browser_cache::forget_post_answers(&self.home.join(PROFILE_SUBDIR));
        Ok(())
    }
}

/// Owns the browser process group until the exit-watcher thread takes over; kills and
/// reaps the child on drop if any watcher thread spawn fails in `watch_run`.
struct ChildGuard {
    pid: u32,
    child: Option<Child>,
}

impl ChildGuard {
    fn new(pid: u32, child: Child) -> Self {
        Self {
            pid,
            child: Some(child),
        }
    }

    fn take_stdout(&mut self) -> Option<std::process::ChildStdout> {
        self.child.as_mut().and_then(|c| c.stdout.take())
    }

    fn into_inner(mut self) -> Option<Child> {
        self.child.take()
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            kill_group(self.pid);
            let _ = child.wait();
        }
    }
}

/// Owns the per-run X11 fit watcher child and cleanly terminates/reaps it on drop.
struct FitGuard(Option<Child>);

impl FitGuard {
    fn pid(&self) -> Option<u32> {
        self.0.as_ref().map(Child::id)
    }

    fn stop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for FitGuard {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Opens a web address or writes the local check page for `config`.
fn target(page: &BrowserPage, config: &str) -> Result<String> {
    match page {
        BrowserPage::Web(url) => Ok(url.as_str().to_owned()),
        BrowserPage::Check => {
            browser_check::write(Path::new(CHECK_FILE), config).context("the check page")?;
            Ok(CHECK_URL.to_owned())
        }
    }
}
