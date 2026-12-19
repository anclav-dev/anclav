//! Pending permission-ask queue and completed-runs ring buffer for [`Live`] (ADR 0038).

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anclav_domain::{AllowedBy, Answer, ToolAsk, ToolAskKind, ToolRun, ToolRunResult};
use anclav_guest_protocol::host_build::HostBuildRun;

use crate::live::Live;

/// Default maximum time a tool permission ask waits for the person's answer (ADR 0038).
pub const DEFAULT_ASK_TIMEOUT: Duration = Duration::from_secs(120);
/// Maximum completed or denied tool runs buffered in memory before oldest are dropped.
const MAX_BUFFERED_RUNS: usize = 200;
/// Maximum simultaneous pending permission asks held in memory.
const MAX_PENDING_ASKS: usize = 16;
/// Maximum simultaneous pending `RequestEnable` asks (strictly below `MAX_CONCURRENT_CONNS`).
pub(crate) const MAX_PENDING_ENABLE_ASKS: usize = 2;
/// Maximum distinct tool names remembered as denied per VM session (fail-closed cap).
pub(crate) const MAX_DENIED_ENABLES: usize = 64;
/// Poll slice while waiting for an ask answer so bridge/VM stops wake promptly.
const ASK_WAIT_SLICE: Duration = Duration::from_millis(200);

/// Typed result of waiting on a pending permission ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AskOutcome {
    Answered(Answer),
    TimedOut,
    Stopped,
    Saturated,
}

#[derive(Debug)]
pub(crate) struct PendingAsk {
    pub(crate) order: u64,
    pub(crate) ask: ToolAsk,
    pub(crate) deadline: Instant,
    pub(crate) reply: Sender<Answer>,
}

impl Live {
    pub(crate) fn clear_pending_asks(&self) {
        let had_any = {
            let mut guard = self.lock_tools();
            let had = !guard.pending_asks.is_empty();
            guard.pending_asks.clear();
            had
        };
        if had_any {
            self.observer.on_asks_changed();
        }
    }

    /// Enqueues a permission ask, notifies the observer, and waits up to `timeout`
    /// (or bridge stop) for the person's answer.
    pub(crate) fn ask_and_wait(
        &self,
        make_ask: impl FnOnce(String, u64, u64) -> ToolAsk,
        timeout: Duration,
    ) -> AskOutcome {
        let (ask_id, deadline, rx) = {
            let mut guard = self.lock_tools();
            if self.is_stopped() {
                return AskOutcome::Stopped;
            }
            if guard.pending_asks.len() >= MAX_PENDING_ASKS {
                return AskOutcome::Saturated;
            }
            let order = guard.next_ask_seq.saturating_add(1);
            let ask_id = format!("{}:{}:ask-{order}", self.profile_id, std::process::id());
            let asked_at = now_unix_secs();
            let waits_for = timeout.as_secs();
            let ask = make_ask(ask_id.clone(), asked_at, waits_for);
            if ask.kind == ToolAskKind::Enable {
                if guard.denied_enables.len() >= MAX_DENIED_ENABLES {
                    return AskOutcome::Saturated;
                }
                let pending_enables = guard
                    .pending_asks
                    .values()
                    .filter(|p| p.ask.kind == ToolAskKind::Enable)
                    .count();
                let duplicate = guard
                    .pending_asks
                    .values()
                    .any(|p| p.ask.kind == ToolAskKind::Enable && p.ask.tool_name == ask.tool_name);
                if pending_enables >= MAX_PENDING_ENABLE_ASKS || duplicate {
                    return AskOutcome::Saturated;
                }
            }
            guard.next_ask_seq = order;
            let deadline = Instant::now() + timeout;
            let (tx, rx) = mpsc::channel();
            guard.pending_asks.insert(
                ask_id.clone(),
                PendingAsk {
                    order,
                    ask,
                    deadline,
                    reply: tx,
                },
            );
            (ask_id, deadline, rx)
        };
        self.observer.on_asks_changed();

        let outcome = loop {
            if self.is_stopped() {
                break AskOutcome::Stopped;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break AskOutcome::TimedOut;
            }
            match rx.recv_timeout(left.min(ASK_WAIT_SLICE)) {
                Ok(answer) => return AskOutcome::Answered(answer),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return AskOutcome::Stopped,
            }
        };

        let removed = self.lock_tools().pending_asks.remove(&ask_id).is_some();
        if removed {
            self.observer.on_asks_changed();
        }
        outcome
    }

    /// Returns all currently open asks, sorted oldest first, with remaining `waits_for` seconds.
    pub fn asks(&self) -> Vec<ToolAsk> {
        let now = Instant::now();
        let guard = self.lock_tools();
        let mut entries: Vec<&PendingAsk> = guard.pending_asks.values().collect();
        entries.sort_by_key(|entry| entry.order);
        entries
            .into_iter()
            .map(|entry| {
                let mut ask = entry.ask.clone();
                ask.waits_for = entry.deadline.saturating_duration_since(now).as_secs();
                ask
            })
            .collect()
    }

    /// Alias for [`Self::asks`].
    pub fn open_asks(&self) -> Vec<ToolAsk> {
        self.asks()
    }

    /// Delivers the person's answer to `ask_id`, removing it and notifying the observer.
    pub fn answer_ask(&self, ask_id: &str, answer: Answer) -> bool {
        let entry = self.lock_tools().pending_asks.remove(ask_id);
        let Some(entry) = entry else {
            return false;
        };
        let _ = entry.reply.send(answer);
        self.observer.on_asks_changed();
        true
    }

    /// Records a completed or denied computer-tool run in memory and notifies the observer.
    pub(crate) fn record_run(
        &self,
        req: &HostBuildRun,
        duration_ms: Option<u64>,
        result: ToolRunResult,
        allowed_by: Option<AllowedBy>,
    ) {
        {
            let mut guard = self.lock_tools();
            guard.next_run_seq = guard.next_run_seq.saturating_add(1);
            let id = format!("run-{}", guard.next_run_seq);
            if guard.runs.len() >= MAX_BUFFERED_RUNS {
                let _ = guard.runs.pop_front();
            }
            guard.runs.push_back(ToolRun {
                id,
                tool_name: req.program.clone(),
                project: req.project.clone(),
                args: req.args.clone(),
                at: now_unix_secs(),
                duration_ms,
                result,
                allowed_by,
            });
        }
        self.observer.on_runs_changed();
    }

    /// Drains all buffered completed/denied tool runs in FIFO order.
    pub fn drain_runs(&self) -> Vec<ToolRun> {
        self.lock_tools().runs.drain(..).collect()
    }
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}
