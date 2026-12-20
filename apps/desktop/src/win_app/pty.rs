//! Embedded Windows `ConPTY` terminal sessions backed by `portable-pty` + `wsl.exe`.
//!
//! - Keeps `ChildKiller` separate from `Child` (owned solely by the reader thread)
//!   so `close()` / `close_all()` never block on `child.wait()`, and early reader
//!   exit kills the child before reaping it.
//! - Keyed by `(profile_id, slot)` for greetings and multi-tab terminals; greetings
//!   are emitted directly to `events` (never written to PTY stdin).
//! - Buffers `terminal_type` input in `pending_typed` until the PTY produces its
//!   first output byte, then flushes off-thread so startup scripts never fail.

use std::collections::HashMap;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anclav_win_host::terminal_ssh_spec;
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde::Serialize;
use tauri::AppHandle;
use tauri::ipc::{Channel, InvokeResponseBody};

use crate::win_app::pty_io::{
    PacingState, ReaderArgs, SessionMeta, flush_pending_typed, push_pending_typed, screen_name,
    slot_key, spawn_reader_thread,
};

pub const TERMINAL_ENDED_EVENT: &str = "terminal-ended";
const GUEST_TERM: &str = "xterm-256color";
const ACTIVITY_TOUCH_COOLDOWN: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TerminalEvent {
    Exit { code: Option<u32> },
}

#[derive(Debug, Clone, Serialize)]
pub struct TerminalOpened {
    pub terminal: u32,
    pub away: bool,
}

trait PtyHandle: Send {
    fn resize_pty(&self, size: PtySize) -> Result<(), String>;
}

impl PtyHandle for Box<dyn MasterPty + Send> {
    fn resize_pty(&self, size: PtySize) -> Result<(), String> {
        self.resize(size).map_err(|e| e.to_string())
    }
}

struct PtySession {
    profile_id: String,
    slot: u32,
    ready: Arc<AtomicBool>,
    events: Arc<dyn Fn(InvokeResponseBody) + Send + Sync>,
    pacing: Arc<PacingState>,
    // Declared BEFORE `master` so Rust closes the input pipe before `MasterPty` calls `ClosePseudoConsole`.
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    master: Arc<Mutex<Box<dyn PtyHandle>>>,
    killer: Arc<Mutex<Box<dyn ChildKiller + Send + Sync>>>,
}

/// Manages active Windows `ConPTY` terminal sessions for `xterm.js`.
impl SessionMeta for Arc<PtySession> {
    fn is_primary_for(&self, profile_id: &str) -> bool {
        self.profile_id == profile_id && self.slot == 0
    }
}

#[derive(Default)]
struct TerminalEpochs {
    clear_epoch: u64,
    profile_epochs: HashMap<String, u64>,
}

enum CommitSession {
    Committed { greeting: Option<String>, replaced: Vec<Arc<PtySession>> },
    Stale(Arc<PtySession>),
}

enum TypeAction {
    WriteDirect(Arc<PtySession>),
    FlushQueued(Arc<PtySession>),
    Buffered,
}

#[derive(Default)]
pub struct WinTerminals {
    next_id: AtomicU32,
    sessions: Arc<Mutex<HashMap<u32, Arc<PtySession>>>>,
    epochs: Mutex<TerminalEpochs>,
    pending_greetings: Mutex<HashMap<(String, u32), String>>,
    pending_typed: Arc<Mutex<HashMap<String, Vec<String>>>>,
    activity_last: Mutex<HashMap<String, Instant>>,
}

impl std::fmt::Debug for WinTerminals {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let count = self.sessions.lock().unwrap_or_else(PoisonError::into_inner).len();
        f.debug_struct("WinTerminals").field("active", &count).finish_non_exhaustive()
    }
}

impl WinTerminals {
    pub fn snapshot_open_epoch(&self, profile_id: &str) -> (u64, u64) {
        let ep = self.epochs.lock().unwrap_or_else(PoisonError::into_inner);
        (ep.clear_epoch, ep.profile_epochs.get(profile_id).copied().unwrap_or(0))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn open(
        &self,
        app: AppHandle,
        profile_id: &str,
        slot: Option<u32>,
        cols: u16,
        rows: u16,
        events: Channel<InvokeResponseBody>,
        open_epoch: (u64, u64),
        still_live: impl Fn() -> bool,
    ) -> Result<TerminalOpened, String> {
        if !still_live() || self.snapshot_open_epoch(profile_id) != open_epoch {
            return Err("terminal open cancelled".into());
        }
        let spec = terminal_ssh_spec(profile_id)?;
        let pair = native_pty_system()
            .openpty(PtySize { rows: rows.max(4), cols: cols.max(20), pixel_width: 0, pixel_height: 0 })
            .map_err(|e| format!("openpty: {e}"))?;

        let mut cmd = CommandBuilder::new(&spec.program);
        for arg in &spec.args { cmd.arg(arg); }
        for key in &spec.cleared_env { cmd.env_remove(key); }
        for (k, v) in &spec.env { cmd.env(k, v); }
        cmd.env("TERM", GUEST_TERM);

        let mut child = pair.slave.spawn_command(cmd).map_err(|e| format!("spawn ssh pty: {e}"))?;
        drop(pair.slave);

        let killer = child.clone_killer();
        let reader = match pair.master.try_clone_reader() {
            Ok(r) => r,
            Err(e) => { let _ = child.kill(); let _ = child.wait(); return Err(format!("clone pty reader: {e}")); }
        };
        let writer = match pair.master.take_writer() {
            Ok(w) => w,
            Err(e) => { let _ = child.kill(); let _ = child.wait(); return Err(format!("take pty writer: {e}")); }
        };

        let id = self.next_id.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        let slot_norm = slot_key(slot);
        let screen = screen_name(profile_id, slot);
        let ready = Arc::new(AtomicBool::new(false));
        let pacing = Arc::new(PacingState::default());
        let writer_arc: Arc<Mutex<Box<dyn Write + Send>>> = Arc::new(Mutex::new(writer));
        let killer_arc: Arc<Mutex<Box<dyn ChildKiller + Send + Sync>>> = Arc::new(Mutex::new(killer));
        let events_tx = events.clone();
        let session = Arc::new(PtySession {
            profile_id: profile_id.to_owned(), slot: slot_norm, ready: Arc::clone(&ready),
            events: Arc::new(move |body| { let _ = events_tx.send(body); }),
            pacing: Arc::clone(&pacing), writer: Arc::clone(&writer_arc),
            master: Arc::new(Mutex::new(Box::new(pair.master) as Box<dyn PtyHandle>)),
            killer: Arc::clone(&killer_arc),
        });
        let (greeting, replaced) = match self.commit_session(id, profile_id, slot_norm, open_epoch, &still_live, session) {
            CommitSession::Committed { greeting, replaced } => (greeting, replaced),
            CommitSession::Stale(stale_session) => {
                pacing.mark_ending();
                drop(reader);
                drop(writer_arc);
                let _ = child.kill();
                let _ = child.wait();
                drop(stale_session);
                return Err("terminal open cancelled".into());
            }
        };
        teardown_sessions(replaced, false);
        spawn_reader_thread(ReaderArgs {
            app, id, profile_id: profile_id.to_owned(), slot: slot_norm, screen, greeting,
            reader, child, events, ready, pacing, writer: writer_arc, killer: killer_arc,
            sessions: Arc::clone(&self.sessions), pending_typed: Arc::clone(&self.pending_typed),
        });
        Ok(TerminalOpened { terminal: id, away: false })
    }

    fn commit_session(
        &self,
        id: u32,
        profile_id: &str,
        slot_norm: u32,
        open_epoch: (u64, u64),
        still_live: impl Fn() -> bool,
        session: Arc<PtySession>,
    ) -> CommitSession {
        let mut guard = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        let cur_epoch = self.snapshot_open_epoch(profile_id);
        if !still_live() || cur_epoch != open_epoch { return CommitSession::Stale(session); }
        let greeting = self.pending_greetings.lock().unwrap_or_else(PoisonError::into_inner)
            .remove(&(profile_id.to_owned(), slot_norm));
        let dup_ids: Vec<u32> = guard.iter().filter(|(_, s)| s.profile_id == profile_id && s.slot == slot_norm)
            .map(|(&existing_id, _)| existing_id).collect();
        let replaced = dup_ids.into_iter().filter_map(|k| guard.remove(&k)).collect();
        guard.insert(id, session);
        CommitSession::Committed { greeting, replaced }
    }

    pub fn write(&self, id: u32, data: &str) -> Result<(), String> {
        let sess = self.get(id)?;
        let mut wr = sess.writer.lock().unwrap_or_else(PoisonError::into_inner);
        wr.write_all(data.as_bytes()).and_then(|()| wr.flush()).map_err(|e| e.to_string())
    }

    pub fn drawn(&self, id: u32, bytes: usize) {
        if let Ok(sess) = self.get(id) { sess.pacing.ack(bytes); }
    }

    /// Stores pending greeting for `(profile_id, slot)` or emits it immediately to
    /// the active terminal's `events` channel (never writes to PTY stdin).
    pub fn set_greeting(&self, profile_id: &str, slot: Option<u32>, text: &str) {
        let slot_norm = slot_key(slot);
        let active = {
            let guard = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(sess) = guard.values().find(|s| s.profile_id == profile_id && s.slot == slot_norm).cloned() {
                Some(sess)
            } else {
                self.pending_greetings.lock().unwrap_or_else(PoisonError::into_inner)
                    .insert((profile_id.to_owned(), slot_norm), text.to_owned());
                None
            }
        };
        if let Some(sess) = active && !text.is_empty() {
            let bytes = text.as_bytes().to_vec();
            sess.pacing.record_sent(bytes.len());
            (sess.events)(InvokeResponseBody::Raw(bytes));
        }
    }

    /// Writes `text` into the profile's primary active PTY if it has already started
    /// producing output, or buffers it in `pending_typed` until the first output byte.
    /// If `pending_typed` already holds buffered chunks (e.g. primary closed before first
    /// output while a ready secondary tab remains), appends in FIFO order and flushes.
    pub fn type_to_profile(&self, profile_id: &str, text: &str) {
        if text.is_empty() { return; }
        let action = {
            let guard = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
            let target = guard
                .values()
                .find(|s| s.profile_id == profile_id && s.slot == 0)
                .or_else(|| guard.values().find(|s| s.profile_id == profile_id))
                .cloned();
            let mut pending = self.pending_typed.lock().unwrap_or_else(PoisonError::into_inner);
            match target {
                Some(sess) if sess.ready.load(Ordering::Acquire) => {
                    if pending.get(profile_id).is_some_and(|q| !q.is_empty()) {
                        push_pending_typed(&mut pending, profile_id, text);
                        sess.ready.store(false, Ordering::Release);
                        TypeAction::FlushQueued(sess)
                    } else {
                        TypeAction::WriteDirect(sess)
                    }
                }
                _ => {
                    push_pending_typed(&mut pending, profile_id, text);
                    TypeAction::Buffered
                }
            }
        };

        let sess = match action {
            TypeAction::Buffered => return,
            TypeAction::FlushQueued(sess) => {
                flush_pending_typed(&self.pending_typed, &sess.ready, &sess.pacing, profile_id, &sess.writer);
                return;
            }
            TypeAction::WriteDirect(sess) => sess,
        };

        let write_res = {
            let mut wr = sess.writer.lock().unwrap_or_else(PoisonError::into_inner);
            wr.write_all(text.as_bytes()).and_then(|()| wr.flush())
        };
        if write_res.is_err() {
            let mut pending = self.pending_typed.lock().unwrap_or_else(PoisonError::into_inner);
            if !sess.pacing.is_ending() {
                push_pending_typed(&mut pending, profile_id, text);
            }
        }
    }

    pub fn resize(&self, id: u32, cols: u16, rows: u16) -> Result<(), String> {
        let sess = self.get(id)?;
        let size = PtySize { rows: rows.max(4), cols: cols.max(20), pixel_width: 0, pixel_height: 0 };
        sess.master.lock().unwrap_or_else(PoisonError::into_inner).resize_pty(size)
    }

    pub fn close(&self, id: u32) {
        let sess = self.sessions.lock().unwrap_or_else(PoisonError::into_inner).remove(&id);
        if let Some(sess) = sess {
            sess.pacing.mark_ending();
            teardown_sessions(vec![sess], false);
        }
    }

    /// Closes all active PTY sessions for `profile_id` and clears its queued
    /// greetings, typed input, and idle-activity timestamps.
    pub fn clear_profile(&self, profile_id: &str) {
        let removed: Vec<Arc<PtySession>> = {
            let mut guard = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
            {
                let mut ep = self.epochs.lock().unwrap_or_else(PoisonError::into_inner);
                let e = ep.profile_epochs.entry(profile_id.to_owned()).or_insert(0);
                *e = e.wrapping_add(1);
            }
            let ids: Vec<u32> = guard.iter().filter(|(_, s)| s.profile_id == profile_id).map(|(&id, _)| id).collect();
            let removed: Vec<Arc<PtySession>> = ids.into_iter().filter_map(|id| guard.remove(&id)).collect();
            for sess in &removed { sess.pacing.mark_ending(); }
            self.pending_greetings.lock().unwrap_or_else(PoisonError::into_inner).retain(|(pid, _), _| pid != profile_id);
            self.pending_typed.lock().unwrap_or_else(PoisonError::into_inner).remove(profile_id);
            removed
        };
        teardown_sessions(removed, false);
        self.activity_last.lock().unwrap_or_else(PoisonError::into_inner).remove(profile_id);
    }

    fn drain_all_sessions(&self) -> Vec<Arc<PtySession>> {
        let mut guard = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        {
            let mut ep = self.epochs.lock().unwrap_or_else(PoisonError::into_inner);
            ep.clear_epoch = ep.clear_epoch.wrapping_add(1);
            ep.profile_epochs.clear();
        }
        let drained: Vec<Arc<PtySession>> = guard.drain().map(|(_, s)| s).collect();
        for sess in &drained { sess.pacing.mark_ending(); }
        self.pending_greetings.lock().unwrap_or_else(PoisonError::into_inner).clear();
        self.pending_typed.lock().unwrap_or_else(PoisonError::into_inner).clear();
        drained
    }

    pub fn close_all(&self) { teardown_sessions(self.drain_all_sessions(), false); }
    pub fn close_all_blocking(&self) { teardown_sessions(self.drain_all_sessions(), true); }

    pub fn profile_of(&self, id: u32) -> Option<String> {
        self.get(id).ok().map(|s| s.profile_id.clone())
    }

    /// Returns `true` at most once every 30s per `profile_id` so active `ConPTY`
    /// typing keeps the VM's idle timer alive without spamming daemon RPCs.
    pub fn claim_activity_touch(&self, profile_id: &str, now: Instant) -> bool {
        let mut map = self.activity_last.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(&prev) = map.get(profile_id)
            && now.saturating_duration_since(prev) < ACTIVITY_TOUCH_COOLDOWN
        {
            return false;
        }
        if map.len() > 256 {
            map.retain(|_, &mut t| now.saturating_duration_since(t) < ACTIVITY_TOUCH_COOLDOWN);
        }
        map.insert(profile_id.to_owned(), now);
        true
    }

    fn get(&self, id: u32) -> Result<Arc<PtySession>, String> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner).get(&id).cloned()
            .ok_or_else(|| "terminal not found".to_owned())
    }
}

/// Kills and drops removed `ConPTY` sessions off Tokio/UI threads (unless `blocking`
/// is true during process exit) so `ClosePseudoConsole` never stalls async workers.
fn teardown_sessions(sessions: Vec<Arc<PtySession>>, blocking: bool) {
    if sessions.is_empty() { return; }
    for sess in &sessions { sess.pacing.mark_ending(); }
    let work = move || {
        for sess in &sessions {
            let _ = sess.killer.lock().unwrap_or_else(PoisonError::into_inner).kill();
        }
        drop(sessions);
    };
    if blocking {
        work();
    } else if let Ok(rt) = tokio::runtime::Handle::try_current() {
        drop(rt.spawn_blocking(work));
    } else {
        drop(tauri::async_runtime::spawn_blocking(work));
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
#[path = "pty_tests.rs"]
mod tests;
