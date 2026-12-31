//! Keeps the tunnel's `ssh` running while the profile runs (ADR 0035): when it exits
//! (the network dropped, the server restarted, the computer slept), it is started
//! again on the same socket, after 1 s doubling up to 30 s while it keeps failing.
//! In between, connections find no tunnel and fail closed.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process::Child;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use super::agent::Agent;
use super::ops::{AttemptErr, Files, spawn_ssh, stop_child, wait_for_ready, write_pid_file};
use super::watchdog::Watchdog;
use super::{SshTunnelConfig, SshTunnelError};

const BACKOFF_MIN: Duration = Duration::from_secs(1);
const BACKOFF_MAX: Duration = Duration::from_secs(30);
/// How often a running `ssh` is looked at.
const WATCH: Duration = Duration::from_millis(200);

/// Process-wide count of supervised SSH tunnel reconnects so `Stack`/`Network`
/// can detect a reconnect and re-verify an active exit pin fail-closed.
static GLOBAL_RECONNECTS: AtomicU64 = AtomicU64::new(0);

pub(crate) fn global_reconnects() -> u64 {
    GLOBAL_RECONNECTS.load(Ordering::Acquire)
}

/// Everything one start of `ssh` needs.
pub(super) struct Launcher {
    pub cfg: SshTunnelConfig,
    pub work_dir: PathBuf,
    pub socket: PathBuf,
    pub known_hosts: PathBuf,
    pub pid_file: Option<PathBuf>,
    pub ssh_bin: OsString,
    pub timeout: Duration,
}

impl Launcher {
    /// One start: the key into a fresh agent, `ssh` logged in and listening on the
    /// socket, the agent stopped again. The PID file names `ssh` (and the agent,
    /// while it runs) from the moment `ssh` exists, so a VMM killed mid-start
    /// leaves nothing the reapers cannot find.
    pub(super) fn launch(&self, cancelled: &dyn Fn() -> bool) -> Result<Live, SshTunnelError> {
        let _ = fs::remove_file(&self.socket);
        let public_key = self.work_dir.join("id.pub");
        let agent = Agent::start(
            &self.work_dir,
            &self.cfg.private_key,
            self.cfg.passphrase.as_ref().map(|p| p.as_str()),
            &|pid| self.note(&[pid]),
        )?;
        let jump = self
            .cfg
            .jump
            .as_deref()
            .map(|jump| {
                super::jump::Jump::start(&self.work_dir, jump, &self.cfg.host, self.cfg.port, &|pid| {
                    self.note(&[agent.pid(), pid])
                })
            })
            .transpose()?;
        let files = Files {
            jump: jump.as_ref().map(|j| j.command.clone()),
            socket: &self.socket,
            public_key: &public_key,
            agent: agent.socket(),
            known_hosts: &self.known_hosts,
        };
        let stderr = self.work_dir.join("ssh.err");
        let mut ssh = spawn_ssh(&self.ssh_bin, &self.cfg, &files, &stderr)?;
        let watched = Watchdog::start(ssh.id(), &format!("-D {}", self.socket.display())).and_then(|w| {
            let mut pids = vec![ssh.id(), agent.pid()];
            if let Some(j) = &jump {
                pids.push(j.agent.pid());
            }
            self.note(&pids).map(|()| w)
        });
        let watchdog = match watched {
            Ok(w) => w,
            Err(e) => {
                stop_child(&mut ssh);
                return Err(SshTunnelError::Io(e));
            }
        };
        let ready = wait_for_ready(&mut ssh, &self.socket, &stderr, self.timeout, cancelled);
        drop(jump);
        drop(agent);
        let _ = fs::remove_file(&public_key);
        let failed = match ready {
            Ok(()) => self.note(&[ssh.id()]).err().map(SshTunnelError::Io),
            Err(AttemptErr::Exited(detail)) => Some(SshTunnelError::StartupFailed(detail)),
            Err(AttemptErr::TimedOut) => Some(SshTunnelError::StartupTimeout),
            Err(AttemptErr::Cancelled) => {
                Some(SshTunnelError::StartupFailed("the tunnel was stopped".into()))
            }
            Err(AttemptErr::Io(e)) => Some(SshTunnelError::Io(e)),
        };
        if let Some(e) = failed {
            stop_child(&mut ssh);
            return Err(e);
        }
        Ok(Live { ssh, watchdog })
    }

    fn note(&self, pids: &[u32]) -> io::Result<()> {
        self.pid_file
            .as_ref()
            .map_or(Ok(()), |pid_file| write_pid_file(pid_file, pids))
    }
}

/// A started `ssh` and the watchdog that stops it with the VMM.
#[derive(Debug)]
pub(super) struct Live {
    ssh: Child,
    watchdog: Watchdog,
}

impl Live {
    fn stop(mut self) {
        stop_child(&mut self.ssh);
        drop(self.watchdog);
    }
}

/// The running `ssh`, shared by the tunnel and its supervisor.
#[derive(Debug, Default)]
pub(super) struct Running {
    child: Mutex<Option<Live>>,
    stopped: Mutex<bool>,
    wake: Condvar,
    reconnects: Arc<AtomicU64>,
}

impl Running {
    fn child(&self) -> MutexGuard<'_, Option<Live>> {
        self.child.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn stopped(&self) -> bool {
        *self.stopped.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits `d`, or less when the tunnel stops; whether it stopped.
    fn sleep(&self, d: Duration) -> bool {
        let stopped = self.stopped.lock().unwrap_or_else(PoisonError::into_inner);
        let (stopped, _) = self
            .wake
            .wait_timeout_while(stopped, d, |s| !*s)
            .unwrap_or_else(PoisonError::into_inner);
        *stopped
    }

    pub(super) fn stop(&self) {
        *self.stopped.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.wake.notify_all();
    }

    pub(super) fn reconnects(&self) -> Arc<AtomicU64> {
        Arc::clone(&self.reconnects)
    }

    pub(super) fn pid(&self) -> Option<u32> {
        self.child().as_ref().map(|l| l.ssh.id())
    }

    pub(super) fn is_alive(&self) -> bool {
        self.child()
            .as_mut()
            .is_some_and(|l| matches!(l.ssh.try_wait(), Ok(None)))
    }

    pub(super) fn kill_child(&self) {
        if let Some(live) = self.child().take() {
            live.stop();
        }
    }

    /// Closes the watchdog's pipe as the VMM's end would.
    #[cfg(test)]
    pub(super) fn sever_watchdog(&self) {
        if let Some(live) = self.child().as_mut() {
            live.watchdog.sever();
        }
    }
}

/// Watches `child` on a thread of its own, starting `ssh` again whenever it ends,
/// until the tunnel stops.
pub(super) fn watch(launcher: Launcher, child: Live) -> io::Result<(Arc<Running>, JoinHandle<()>)> {
    let running = Arc::new(Running::default());
    *running.child() = Some(child);
    let run = Arc::clone(&running);
    match std::thread::Builder::new()
        .name("ssh-tunnel".into())
        .spawn(move || supervise(&launcher, &run))
    {
        Ok(handle) => Ok((running, handle)),
        Err(e) => {
            running.kill_child();
            Err(e)
        }
    }
}

fn supervise(launcher: &Launcher, run: &Running) {
    let mut backoff = BACKOFF_MIN;
    loop {
        while run.is_alive() {
            if run.sleep(WATCH) {
                return;
            }
        }
        // The one that ended, and its watchdog, go before another starts.
        if let Some(ended) = run.child().take() {
            ended.stop();
        }
        if run.sleep(backoff) {
            return;
        }
        match launcher.launch(&|| run.stopped()) {
            Ok(live) => {
                *run.child() = Some(live);
                run.reconnects.fetch_add(1, Ordering::Release);
                GLOBAL_RECONNECTS.fetch_add(1, Ordering::Release);
                backoff = BACKOFF_MIN;
            }
            Err(_) => backoff = (backoff * 2).min(BACKOFF_MAX),
        }
    }
}
