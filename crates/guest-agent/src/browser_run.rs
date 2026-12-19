//! Starting, watching and stopping a browser run (ADR 0009): spawns the
//! namespace (a PID namespace too under agent control, ADR 0031) with the profile's user, tracks readiness and startup
//! timeout, and shuts the process group down cleanly on close.

use std::fs;
use std::io::{BufRead, BufReader};
use std::os::unix::fs::{PermissionsExt, chown};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::Ordering;
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

use anclav_domain::{BrowserFault, BrowserPage, TAB_SLEEPER_USER_CHROME_PREF};
use anclav_guest_protocol::{BrowserCommand, BrowserState};
use anyhow::{Context, Result, bail};

use super::guards::{ChildGuard, FitGuard};
use super::{ASK_LIMIT, Browser, QUIT_LIMIT, Run, START_LIMIT, Screen, Started};
use crate::browser_fit::{DIALOG_LINE, FIT_DISPLAY_ARG};
use crate::browser_layer::{self, mount_layer, read_seen};
use crate::browser_limits::{self, Laid, MANIFEST_MAX, X11_SOCKET};
use crate::browser_outcome::{ended_how, last_lines};
use crate::browser_override;
use crate::browser_plan::{
    CHECK_FILE, CHECK_URL, PROFILE_SUBDIR, READY_LINE, SCRIPT, VIEW_DIR, VIEW_SOCKET, http3_pref, script_args,
};
use crate::system::cmd;
use crate::work::{Deadline, TimedOut, kill_group};
use crate::{browser_cache, browser_check, browser_profile, browser_screen, browser_wm};

/// A browser asked to close has ended well within this; a start waits for it.
const CLOSE_LIMIT: Duration = Duration::from_secs(10);
/// Grace after `SIGTERM` before escalating to `SIGKILL` on the browser group.
const TERM_GRACE: Duration = Duration::from_secs(3);
/// After `unshare`'s own arguments (`browser_limits::unshare_args`): `SCRIPT`.
const RUN_SCRIPT: [&str; 5] = ["--", "sh", "-c", SCRIPT, "sh"];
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
            agent_control,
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
        let url = url.as_ref();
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
            let started = r.started.config.clone();
            drop(run);
            return url.map_or(Ok(()), |u| self.page(target(u, &started)?).map(drop));
        }
        drop(run);
        mount_layer(deadline).context("the browser's layer")?;
        self.prepare(&prefs, tab_discard_minutes)
            .context("the browser's folders")?;
        let (config, tabs_on) = self.with_tabs(config);
        let config = config.as_str();
        let ov_dir = browser_override::prepare_override(&Deadline::after(OVERRIDE_PREPARE_LIMIT))
            .context("the browser's update")?;
        let fonts = browser_layer::fonts(system, font_disk, ov_dir.as_deref(), &Deadline::after(ASK_LIMIT))
            .context("the browser's fonts")?;
        let ids = if agent_control {
            let read = |path: &str| read_seen(&self.home, ov_dir.as_deref(), path, MANIFEST_MAX);
            browser_limits::addon_ids(config, read)
        } else {
            Vec::new()
        };
        let limits = browser_limits::prepare(agent_control, &ids).context("the agent's limits")?;
        let page = url.map(|u| target(u, config)).transpose()?;
        let home = self.home.to_string_lossy().into_owned();
        let update = ov_dir.as_deref().and_then(Path::to_str);
        let exe = tabs_on.then(|| std::env::current_exe().ok()).flatten();
        let tab_host = exe.as_deref().and_then(Path::to_str);
        let laid = Laid {
            update,
            limits,
            tab_host,
        };
        self.forget_tabs();
        let args = script_args(&self.user, &home, screen, config, &fonts, laid, page.as_deref());
        let child = Command::new("unshare")
            .args(browser_limits::unshare_args(limits.is_some()))
            .args(RUN_SCRIPT)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()
            .context("start the browser")?;
        let (pid, id) = (child.id(), self.runs.fetch_add(1, Ordering::Relaxed) + 1);
        let limited = limits.is_some();
        let mut fit = self.spawn_fit_watcher(limited);
        let fit_pid = fit.pid();
        let windows = fit.0.as_mut().and_then(|c| c.stdout.take());
        *self.run() = Some(Run {
            pid,
            id,
            fit_pid,
            ready: false,
            waiting: Vec::new(),
            stopping: false,
            timed_out: false,
            // Limited, no watcher means no dialog can be ruled out.
            screen: Screen::of(limited && windows.is_none()),
            started: Started {
                config: config.to_owned(),
                limited,
            },
        });
        if let Some(out) = windows {
            self.watch_dialogs(id, limited, out);
        }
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

    /// Follows what run `id`'s window watcher says of dialog windows. When it
    /// ends while a limited run goes on, no dialog can be ruled out any more.
    fn watch_dialogs(self: &Arc<Self>, id: u32, limited: bool, out: ChildStdout) {
        let me = Arc::clone(self);
        let watching = std::thread::Builder::new()
            .name("browser-dialogs".into())
            .spawn(move || {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    me.set_dialog(id, line == DIALOG_LINE);
                }
                if limited {
                    me.set_dialog(id, true);
                }
            });
        if let Err(e) = watching {
            eprintln!("guest-agent: watch the browser's dialogs: {e:#}");
            if limited {
                self.set_dialog(id, true);
            }
        }
    }

    /// Spawns the unprivileged X11 fit watcher (`fit-display`) as the profile
    /// user, on the display's socket where a `limited` start puts it.
    fn spawn_fit_watcher(&self, limited: bool) -> FitGuard {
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
            .arg(if limited { X11_SOCKET } else { "" })
            .env_clear()
            .env("HOME", &self.home)
            .env("PATH", "/usr/bin:/bin")
            .current_dir("/")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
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
        self.forget_tabs();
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
        let quit_err = browser_screen::quit(Path::new(VIEW_SOCKET)).err();
        if let Some(e) = &quit_err {
            eprintln!("guest-agent: quit the browser: {e:#}");
        }
        let me = Arc::clone(self);
        let spawned = std::thread::Builder::new()
            .name("browser-quit".into())
            .spawn(move || {
                if quit_err.is_some() || !me.ended_within(id, QUIT_LIMIT) {
                    me.escalate_close(id, pid);
                }
            });
        if spawned.is_err() {
            self.escalate_close(id, pid);
        }
        self.ended_within(id, wait);
    }

    fn escalate_close(&self, id: u32, pid: u32) {
        let _ = cmd("kill", &["-TERM", "--", &format!("-{pid}")]);
        if !self.ended_within(id, TERM_GRACE) {
            eprintln!("guest-agent: browser run {id}: still alive after SIGTERM, killing group");
            kill_group(pid);
        }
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
        browser_wm::write_config(self.uid, self.gid)?;
        browser_profile::prepare(&self.home, self.uid, self.gid, prefs)?;
        browser_profile::prepare_tab_sleeper(&self.home, self.uid, self.gid, tab_discard_minutes)?;
        browser_cache::forget_post_answers(&self.home.join(PROFILE_SUBDIR));
        Ok(())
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
