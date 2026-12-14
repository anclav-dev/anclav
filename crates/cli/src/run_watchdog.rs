//! Signal (`SIGINT`/`SIGTERM`/`SIGHUP`) and optional `--ttl` watchdog for `anclav run`.
//! Uses `tokio::signal` and `rustix::process::kill_process` with zero `unsafe`.

use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, AtomicU8, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use anyhow::{Context, Result};
use rustix::process::{Pid, Signal, kill_process, test_kill_process};
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::{Notify, oneshot};

/// Standard `timeout(1)` exit code when `--ttl` expires.
const EXIT_CODE_TTL: u8 = 124;
/// Standard Unix exit code for `SIGHUP` (128 + 1).
const EXIT_CODE_SIGHUP: u8 = 129;
/// Standard Unix exit code for `SIGINT` (128 + 2).
const EXIT_CODE_SIGINT: u8 = 130;
/// Standard Unix exit code for `SIGTERM` (128 + 15).
const EXIT_CODE_SIGTERM: u8 = 143;

/// Grace period after `SIGTERM` before escalating to `SIGKILL`.
const KILL_GRACE: Duration = Duration::from_secs(2);
/// Poll step while waiting for a signalled child to exit before `SIGKILL`.
const KILL_POLL_INTERVAL: Duration = Duration::from_millis(50);

const REASON_NONE: u8 = 0;
const REASON_SIGINT: u8 = 1;
const REASON_SIGTERM: u8 = 2;
const REASON_TTL: u8 = 3;
const REASON_SIGHUP: u8 = 4;

/// Watches `SIGINT`, `SIGTERM`, `SIGHUP`, and optional `--ttl` expiry without `unsafe`,
/// terminating the active SSH child cleanly (escalating `SIGTERM` -> `SIGKILL`) so
/// [`super::EphemeralGuard`] can tear down the VM.
pub(super) struct SessionWatchdog {
    child_pid: Arc<AtomicI32>,
    reason: Arc<AtomicU8>,
    pid_notify: Arc<Notify>,
    cancel_tx: Option<oneshot::Sender<()>>,
    handle: Option<JoinHandle<()>>,
}

impl SessionWatchdog {
    pub(super) fn start(ttl: Option<Duration>) -> Result<Self> {
        let child_pid = Arc::new(AtomicI32::new(0));
        let reason = Arc::new(AtomicU8::new(REASON_NONE));
        let pid_notify = Arc::new(Notify::new());
        let (cancel_tx, cancel_rx) = oneshot::channel();
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<()>>();

        let pid_ref = Arc::clone(&child_pid);
        let reason_ref = Arc::clone(&reason);
        let notify_ref = Arc::clone(&pid_notify);
        let handle = thread::Builder::new()
            .name("anclav-run-watchdog".into())
            .spawn(move || run_watchdog(ttl, cancel_rx, ready_tx, &pid_ref, &reason_ref, &notify_ref))
            .context("spawn disposable vm signal/ttl watchdog")?;

        ready_rx
            .recv()
            .context("watchdog exited before installing signal handlers")??;

        Ok(Self {
            child_pid,
            reason,
            pid_notify,
            cancel_tx: Some(cancel_tx),
            handle: Some(handle),
        })
    }

    pub(super) fn set_child_pid(&self, pid: u32) {
        if let Ok(raw) = i32::try_from(pid) {
            self.child_pid.store(raw, Ordering::SeqCst);
            self.pid_notify.notify_one();
            if self.reason.load(Ordering::SeqCst) != REASON_NONE {
                terminate_child_now(&self.child_pid);
            }
        }
    }

    pub(super) fn clear_child_pid(&self) {
        self.child_pid.store(0, Ordering::SeqCst);
    }

    pub(super) fn exit_code_if_triggered(&self) -> Option<ExitCode> {
        match self.reason.load(Ordering::SeqCst) {
            REASON_SIGINT => Some(ExitCode::from(EXIT_CODE_SIGINT)),
            REASON_SIGTERM => Some(ExitCode::from(EXIT_CODE_SIGTERM)),
            REASON_SIGHUP => Some(ExitCode::from(EXIT_CODE_SIGHUP)),
            REASON_TTL => Some(ExitCode::from(EXIT_CODE_TTL)),
            _ => None,
        }
    }
}

impl Drop for SessionWatchdog {
    fn drop(&mut self) {
        drop(self.cancel_tx.take());
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn run_watchdog(
    ttl: Option<Duration>,
    mut cancel_rx: oneshot::Receiver<()>,
    ready_tx: std::sync::mpsc::Sender<Result<()>>,
    child_pid: &AtomicI32,
    reason: &AtomicU8,
    pid_notify: &Notify,
) {
    let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            let _ = ready_tx.send(Err(e.into()));
            return;
        }
    };
    rt.block_on(async move {
        let mut sigint = match signal(SignalKind::interrupt()) {
            Ok(s) => s,
            Err(e) => {
                let _ = ready_tx.send(Err(e.into()));
                return;
            }
        };
        let mut sigterm = match signal(SignalKind::terminate()) {
            Ok(s) => s,
            Err(e) => {
                let _ = ready_tx.send(Err(e.into()));
                return;
            }
        };
        let mut sighup = match signal(SignalKind::hangup()) {
            Ok(s) => s,
            Err(e) => {
                let _ = ready_tx.send(Err(e.into()));
                return;
            }
        };
        let _ = ready_tx.send(Ok(()));

        let triggered = wait_for_trigger(&mut cancel_rx, &mut sigint, &mut sigterm, &mut sighup, ttl).await;
        if triggered != REASON_NONE {
            let _ = reason.compare_exchange(REASON_NONE, triggered, Ordering::SeqCst, Ordering::SeqCst);
            if triggered == REASON_TTL {
                eprintln!("anclav: ttl expired; stopping disposable vm");
            }
            terminate_with_escalation(child_pid, &mut cancel_rx, pid_notify).await;
        }
    });
}

async fn wait_for_trigger(
    cancel_rx: &mut oneshot::Receiver<()>,
    sigint: &mut tokio::signal::unix::Signal,
    sigterm: &mut tokio::signal::unix::Signal,
    sighup: &mut tokio::signal::unix::Signal,
    ttl: Option<Duration>,
) -> u8 {
    let mut int_fut = std::pin::pin!(sigint.recv());
    let mut term_fut = std::pin::pin!(sigterm.recv());
    let mut hup_fut = std::pin::pin!(sighup.recv());
    let mut ttl_fut = std::pin::pin!(async move {
        match ttl {
            Some(dur) => tokio::time::sleep(dur).await,
            None => std::future::pending::<()>().await,
        }
    });

    std::future::poll_fn(|cx| {
        if std::pin::Pin::new(&mut *cancel_rx).poll(cx).is_ready() {
            return std::task::Poll::Ready(REASON_NONE);
        }
        if int_fut.as_mut().poll(cx).is_ready() {
            return std::task::Poll::Ready(REASON_SIGINT);
        }
        if term_fut.as_mut().poll(cx).is_ready() {
            return std::task::Poll::Ready(REASON_SIGTERM);
        }
        if hup_fut.as_mut().poll(cx).is_ready() {
            return std::task::Poll::Ready(REASON_SIGHUP);
        }
        if ttl_fut.as_mut().poll(cx).is_ready() {
            return std::task::Poll::Ready(REASON_TTL);
        }
        std::task::Poll::Pending
    })
    .await
}

async fn terminate_with_escalation(
    child_pid: &AtomicI32,
    cancel_rx: &mut oneshot::Receiver<()>,
    pid_notify: &Notify,
) {
    let raw = loop {
        let raw = child_pid.load(Ordering::SeqCst);
        if raw > 0 {
            break raw;
        }
        let mut notified = std::pin::pin!(pid_notify.notified());
        let woke = std::future::poll_fn(|cx| {
            if std::pin::Pin::new(&mut *cancel_rx).poll(cx).is_ready() {
                return std::task::Poll::Ready(false);
            }
            if notified.as_mut().poll(cx).is_ready() {
                return std::task::Poll::Ready(true);
            }
            std::task::Poll::Pending
        })
        .await;
        if !woke {
            return;
        }
    };
    let Some(pid) = Pid::from_raw(raw) else {
        return;
    };
    if kill_process(pid, Signal::TERM).is_err() {
        return;
    }
    let deadline = tokio::time::Instant::now() + KILL_GRACE;
    loop {
        if child_pid.load(Ordering::SeqCst) != raw || test_kill_process(pid).is_err() {
            return;
        }
        let now = tokio::time::Instant::now();
        if now >= deadline {
            break;
        }
        let step = KILL_POLL_INTERVAL.min(deadline.saturating_duration_since(now));
        let mut timer = std::pin::pin!(tokio::time::sleep(step));
        let cancelled = std::future::poll_fn(|cx| {
            if std::pin::Pin::new(&mut *cancel_rx).poll(cx).is_ready() {
                return std::task::Poll::Ready(true);
            }
            if timer.as_mut().poll(cx).is_ready() {
                return std::task::Poll::Ready(false);
            }
            std::task::Poll::Pending
        })
        .await;
        if cancelled {
            return;
        }
    }
    if child_pid.load(Ordering::SeqCst) == raw {
        let _ = kill_process(pid, Signal::KILL);
    }
}

fn terminate_child_now(child_pid: &AtomicI32) {
    let raw = child_pid.load(Ordering::SeqCst);
    if raw > 0
        && let Some(pid) = Pid::from_raw(raw)
    {
        let _ = kill_process(pid, Signal::TERM);
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;
    use std::time::Instant;

    use super::*;

    #[test]
    fn watchdog_escalates_sigterm_to_sigkill_when_child_ignores_term() {
        let mut child = Command::new("/bin/sh")
            .args(["-c", "trap '' TERM; while true; do sleep 1; done"])
            .spawn()
            .unwrap();
        let watchdog = SessionWatchdog::start(Some(Duration::from_millis(100))).unwrap();
        watchdog.set_child_pid(child.id());

        let started = Instant::now();
        let status = child.wait().unwrap();
        watchdog.clear_child_pid();

        assert!(
            !status.success(),
            "child ignoring SIGTERM must be killed by SIGKILL"
        );
        assert!(
            started.elapsed() < Duration::from_secs(6),
            "escalation took too long: {:?}",
            started.elapsed()
        );
        assert_eq!(
            watchdog.exit_code_if_triggered(),
            Some(ExitCode::from(EXIT_CODE_TTL))
        );
    }
}
