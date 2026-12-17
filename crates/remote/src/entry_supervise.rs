//! Keeps the SSH entry hop's `ssh -N -D` running while its machine runs (ADR 0029):
//! when it exits (the computer slept, the Wi-Fi changed, the server restarted) it is
//! started again on the same socket, after 1 s doubling up to 30 s while it keeps
//! failing. In between, the machine's connections find no socket and fail closed
//! (`entrySshDown`). It gives up, and stops `ssh`, as soon as the tunnel is no
//! longer this one: its PID file is gone or names another `ssh` (the machine was
//! stopped elsewhere), or no VMM holds the machine's lock any more. There is one
//! supervisor per run folder in this process: a new start or a stop ends the
//! previous one and waits for it, and every launch holds a ticket it checks
//! before it touches the socket or the PID file.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anclav_vmm_protocol::{ENTRY_SSH_PID, LOCK_FILE, cleanup_entry_ssh, lock};

/// How the supervisor paces itself.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Pace {
    /// How often the running `ssh` and the machine are looked at.
    pub watch: Duration,
    pub backoff_min: Duration,
    pub backoff_max: Duration,
    /// How long the tunnel waits for its machine's VMM to appear after it started.
    pub boot_grace: Duration,
}

pub(crate) const PACE: Pace = Pace {
    watch: Duration::from_secs(1),
    backoff_min: Duration::from_secs(1),
    backoff_max: Duration::from_secs(30),
    boot_grace: anclav_vmm_protocol::entry_ssh::ENTRY_BOOT_GRACE,
};

/// The pace inside a machine's entry link: the link itself says how long the
/// machine is being started (its starter still at it), so the supervisor does
/// not give up on its own while the machine has not appeared yet.
pub(crate) const LINK_PACE: Pace = Pace {
    boot_grace: Duration::from_secs(24 * 60 * 60),
    ..PACE
};

/// One start of `ssh`: up and listening, or failed (with the PID it had, if any).
pub(crate) enum Launched {
    Up(Child),
    Down { pid: Option<u32> },
}

/// The PID the run folder's PID file names.
fn named(dir: &Path) -> Option<u32> {
    fs::read_to_string(dir.join(ENTRY_SSH_PID))
        .ok()?
        .trim()
        .parse()
        .ok()
}

fn vmm_alive(dir: &Path) -> bool {
    lock::is_held(&dir.join(LOCK_FILE)).unwrap_or(false)
}

fn stop(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// One start's right to the run folder: a start of the same machine's tunnel
/// (or its stop) takes it away, and nothing holding a lapsed ticket touches the
/// socket or the PID file again.
#[derive(Debug, Clone)]
pub(crate) struct Ticket(Arc<AtomicBool>);

impl Ticket {
    /// Whether this start still owns the run folder's tunnel.
    pub(crate) fn live(&self) -> bool {
        !self.0.load(Ordering::SeqCst)
    }
}

/// The supervisor of each run folder in this process.
struct Running {
    ticket: Ticket,
    thread: Option<JoinHandle<()>>,
}

fn supervisors() -> MutexGuard<'static, HashMap<PathBuf, Running>> {
    static ALL: OnceLock<Mutex<HashMap<PathBuf, Running>>> = OnceLock::new();
    ALL.get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// Ends the tunnel supervisor of `dir`, if one runs: its ticket lapses (a launch in
/// progress gives up before touching anything) and it is waited for.
pub(crate) fn end(dir: &Path) {
    let previous = supervisors().remove(dir);
    if let Some(mut running) = previous {
        running.ticket.0.store(true, Ordering::SeqCst);
        if let Some(thread) = running.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A new start of `dir`'s tunnel: the previous supervisor ended first.
pub(crate) fn begin(dir: &Path) -> Ticket {
    end(dir);
    let ticket = Ticket(Arc::new(AtomicBool::new(false)));
    supervisors().insert(
        dir.to_owned(),
        Running {
            ticket: ticket.clone(),
            thread: None,
        },
    );
    ticket
}

/// Watches `first` (the `ssh` just started for the machine whose run folder is
/// `dir`) on a thread of its own, starting it again with `launch` whenever it ends,
/// while the tunnel is still the machine's and `ticket` lives.
pub(crate) fn supervise(
    dir: PathBuf,
    first: Child,
    pace: Pace,
    ticket: Ticket,
    launch: impl FnMut(&Ticket) -> Launched + Send + 'static,
) -> std::io::Result<()> {
    let key = dir.clone();
    let mine = ticket.clone();
    let thread = std::thread::Builder::new()
        .name("ssh-entry".into())
        .spawn(move || run(&dir, first, pace, &ticket, launch))?;
    let mut all = supervisors();
    match all.get_mut(&key) {
        Some(running) if Arc::ptr_eq(&running.ticket.0, &mine.0) => running.thread = Some(thread),
        // Ended (or started again) meanwhile: the thread sees its lapsed ticket.
        _ => drop(thread),
    }
    Ok(())
}

fn run(dir: &Path, first: Child, pace: Pace, ticket: &Ticket, mut launch: impl FnMut(&Ticket) -> Launched) {
    let started = Instant::now();
    let mut vmm_seen = false;
    let mut pid = first.id();
    let mut live = Some(first);
    let mut up_since = Instant::now();
    let mut backoff = pace.backoff_min;
    let mut next_try: Option<Instant> = None;
    loop {
        std::thread::sleep(pace.watch);
        if !ticket.live() {
            // Started again or stopped: whoever took the ticket cleans up.
            if let Some(child) = live.as_mut() {
                stop(child);
            }
            return;
        }
        let vmm = vmm_alive(dir);
        vmm_seen |= vmm;
        let ours = named(dir) == Some(pid);
        let wanted = ours && (vmm || (!vmm_seen && started.elapsed() < pace.boot_grace));
        if !wanted {
            if let Some(child) = live.as_mut() {
                stop(child);
            }
            if ours {
                cleanup_entry_ssh(dir);
            }
            return;
        }
        if let Some(child) = live.as_mut() {
            if matches!(child.try_wait(), Ok(None)) {
                continue;
            }
            stop(child);
            live = None;
            if up_since.elapsed() >= pace.backoff_max {
                backoff = pace.backoff_min;
            }
            next_try = Some(Instant::now() + backoff);
            backoff = (backoff * 2).min(pace.backoff_max);
            continue;
        }
        if next_try.is_some_and(|at| Instant::now() < at) {
            continue;
        }
        match launch(ticket) {
            Launched::Up(child) => {
                pid = child.id();
                live = Some(child);
                up_since = Instant::now();
                next_try = None;
            }
            Launched::Down { pid: tried } => {
                if let Some(tried) = tried {
                    pid = tried;
                }
                next_try = Some(Instant::now() + backoff);
                backoff = (backoff * 2).min(pace.backoff_max);
            }
        }
    }
}

#[cfg(test)]
#[path = "entry_supervise_tests.rs"]
mod tests;
