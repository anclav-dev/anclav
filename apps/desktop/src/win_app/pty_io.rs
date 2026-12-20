//! Pacing, slot normalization, and buffered-input helpers for Windows `ConPTY` sessions.

use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};

use portable_pty::{Child, ChildKiller};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Emitter};

use crate::win_app::pty::{TERMINAL_ENDED_EVENT, TerminalEvent};

pub(crate) const MAX_UNDRAWN_BYTES: usize = 256 * 1024;
const RESUME_UNDRAWN_BYTES: usize = 128 * 1024;
const MAX_PENDING_TYPED_CHUNKS: usize = 64;

#[derive(Default)]
struct PacingInner {
    undrawn: usize,
    ending: bool,
}

/// Bounded unacknowledged-byte window preventing `WebView2` OOM on rapid PTY output.
#[derive(Default)]
pub(crate) struct PacingState {
    inner: Mutex<PacingInner>,
    cvar: Condvar,
}

impl PacingState {
    pub(crate) fn record_sent(&self, bytes: usize) {
        let mut guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        guard.undrawn = guard.undrawn.saturating_add(bytes);
    }

    pub(crate) fn ack(&self, bytes: usize) {
        let mut guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        guard.undrawn = guard.undrawn.saturating_sub(bytes);
        self.cvar.notify_all();
    }

    pub(crate) fn mark_ending(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        guard.ending = true;
        self.cvar.notify_all();
    }

    pub(crate) fn is_ending(&self) -> bool {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner).ending
    }

    /// Blocks while `undrawn > MAX_UNDRAWN_BYTES` until `undrawn <= RESUME_UNDRAWN_BYTES`
    /// or the session is marked `ending`. Returns `false` when ending.
    pub(crate) fn wait_for_window(&self) -> bool {
        let mut guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        if guard.ending { return false; }
        if guard.undrawn <= MAX_UNDRAWN_BYTES { return true; }
        while !guard.ending && guard.undrawn > RESUME_UNDRAWN_BYTES {
            guard = self.cvar.wait(guard).unwrap_or_else(PoisonError::into_inner);
        }
        !guard.ending
    }
}

pub(crate) fn slot_key(slot: Option<u32>) -> u32 {
    match slot { Some(n) if n > 1 => n, _ => 0 }
}

pub(crate) fn screen_name(profile_id: &str, slot: Option<u32>) -> String {
    match slot { Some(n) if n > 1 => format!("{profile_id}#{n}"), _ => profile_id.to_owned() }
}

pub(crate) fn push_pending_typed(map: &mut HashMap<String, Vec<String>>, profile_id: &str, text: &str) {
    let queue = map.entry(profile_id.to_owned()).or_default();
    if queue.len() < MAX_PENDING_TYPED_CHUNKS { queue.push(text.to_owned()); }
}

pub(crate) fn flush_pending_typed(
    pending_typed: &Arc<Mutex<HashMap<String, Vec<String>>>>,
    ready: &Arc<AtomicBool>,
    pacing: &Arc<PacingState>,
    profile_id: &str,
    writer_arc: &Arc<Mutex<Box<dyn Write + Send>>>,
) {
    let has_queued = {
        let pending = pending_typed.lock().unwrap_or_else(PoisonError::into_inner);
        if pacing.is_ending() { return; }
        let empty = pending.get(profile_id).is_none_or(Vec::is_empty);
        if empty { ready.store(true, Ordering::Release); }
        !empty
    };
    if !has_queued { return; }
    let (pending_ref, ready_ref, pacing_ref, writer_ref, id) = (
        Arc::clone(pending_typed), Arc::clone(ready), Arc::clone(pacing), Arc::clone(writer_arc), profile_id.to_owned(),
    );
    std::thread::spawn(move || drain_pending_typed_to_writer(&pending_ref, &ready_ref, &pacing_ref, &id, &writer_ref));
}

fn re_prepend_pending_typed(
    pending_typed: &Mutex<HashMap<String, Vec<String>>>,
    pacing: &PacingState,
    profile_id: &str,
    mut unwritten: Vec<String>,
) {
    if unwritten.is_empty() { return; }
    let mut pending = pending_typed.lock().unwrap_or_else(PoisonError::into_inner);
    if pacing.is_ending() { return; }
    let existing = pending.remove(profile_id).unwrap_or_default();
    unwritten.extend(existing);
    unwritten.truncate(MAX_PENDING_TYPED_CHUNKS);
    pending.insert(profile_id.to_owned(), unwritten);
}

/// Drains queued `terminal_type` chunks while holding `writer` and keeping `ready == false`
/// until `pending_typed` is empty, guaranteeing strict FIFO ordering against concurrent
/// `type_to_profile` calls (lock order: `writer` -> `pending_typed` -> `pacing`). Any
/// unwritten chunks on write/flush failure are re-prepended unless the session is ending.
pub(crate) fn drain_pending_typed_to_writer(
    pending_typed: &Mutex<HashMap<String, Vec<String>>>,
    ready: &AtomicBool,
    pacing: &PacingState,
    profile_id: &str,
    writer: &Mutex<Box<dyn Write + Send>>,
) {
    let mut wr = writer.lock().unwrap_or_else(PoisonError::into_inner);
    loop {
        let chunks = {
            let mut pending = pending_typed.lock().unwrap_or_else(PoisonError::into_inner);
            if pacing.is_ending() { return; }
            let queued = pending.remove(profile_id).unwrap_or_default();
            if queued.is_empty() {
                ready.store(true, Ordering::Release);
                return;
            }
            queued
        };
        let mut iter = chunks.into_iter();
        while let Some(chunk) = iter.next() {
            if wr.write_all(chunk.as_bytes()).and_then(|()| wr.flush()).is_err() {
                let mut remaining = Vec::with_capacity(1 + iter.len());
                remaining.push(chunk);
                remaining.extend(iter);
                re_prepend_pending_typed(pending_typed, pacing, profile_id, remaining);
                return;
            }
        }
    }
}

pub(crate) trait SessionMeta {
    fn is_primary_for(&self, profile_id: &str) -> bool;
}

pub(crate) struct ReaderArgs<S: SessionMeta + Send + 'static> {
    pub(crate) app: AppHandle,
    pub(crate) id: u32,
    pub(crate) profile_id: String,
    pub(crate) slot: u32,
    pub(crate) screen: String,
    pub(crate) greeting: Option<String>,
    pub(crate) reader: Box<dyn Read + Send>,
    pub(crate) child: Box<dyn Child + Send + Sync>,
    pub(crate) events: Channel<InvokeResponseBody>,
    pub(crate) ready: Arc<AtomicBool>,
    pub(crate) pacing: Arc<PacingState>,
    pub(crate) writer: Arc<Mutex<Box<dyn Write + Send>>>,
    pub(crate) killer: Arc<Mutex<Box<dyn ChildKiller + Send + Sync>>>,
    pub(crate) sessions: Arc<Mutex<HashMap<u32, S>>>,
    pub(crate) pending_typed: Arc<Mutex<HashMap<String, Vec<String>>>>,
}

/// Removes `id` from `sessions` and returns it so the caller always drops `S`
/// outside the `sessions` mutex (preventing `ClosePseudoConsole` under lock).
pub(crate) fn remove_active_session<S>(sessions: &Mutex<HashMap<u32, S>>, id: u32) -> Option<S> {
    let mut guard = sessions.lock().unwrap_or_else(PoisonError::into_inner);
    guard.remove(&id)
}

/// Offloads dropping a removed `PtySession` (`ClosePseudoConsole`) onto a dedicated
/// OS thread so it runs concurrently with output-pipe draining. Returns the held
/// session as a fallback to drop after draining if thread creation fails.
fn offload_session_drop<S: Send + 'static>(sess: Option<S>) -> Option<Arc<Mutex<Option<S>>>> {
    let sess = sess?;
    let holder = Arc::new(Mutex::new(Some(sess)));
    let worker = Arc::clone(&holder);
    let spawned = std::thread::Builder::new().name("anclav-pty-drop".into()).spawn(move || {
        let val = worker.lock().unwrap_or_else(PoisonError::into_inner).take();
        drop(val);
    });
    if spawned.is_ok() { None } else { Some(holder) }
}

/// Reads and discards remaining `ConPTY` output bytes until EOF or error so
/// `conhost.exe` never blocks in `WriteFile` while `ClosePseudoConsole` runs.
fn drain_reader(reader: &mut (impl Read + ?Sized), buf: &mut [u8]) {
    loop {
        match reader.read(buf) {
            Ok(0) => break,
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReadExit { Eof, ReadErr, SendFailed, Ending }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PumpOutcome {
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) exit: ReadExit,
    pub(crate) exit_code: Option<u32>,
    pub(crate) was_active: bool,
    pub(crate) notify_exit: bool,
}

pub(crate) trait PumpHooks {
    fn on_first_read(&mut self);
    fn on_chunk(&mut self, bytes: &[u8]) -> bool;
    fn drop_writer(&mut self);
    fn kill_child(&mut self);
    fn wait_child(&mut self) -> Option<u32>;
}

/// Drives a `ConPTY` output stream until EOF, send failure, or `pacing` ending.
/// On early exit (`SendFailed` / `Ending`), kills the child, removes and offloads
/// `PtySession` drop onto a dedicated thread, and drains `reader` to EOF so
/// `ClosePseudoConsole` never deadlocks on a full `ConPTY` output pipe.
pub(crate) fn pump_pty_reader<S: Send + 'static>(
    mut reader: Box<dyn Read + Send>,
    pacing: &PacingState,
    sessions: &Mutex<HashMap<u32, S>>,
    id: u32,
    initial_send_failed: bool,
    hooks: &mut impl PumpHooks,
) -> PumpOutcome {
    let mut buf = [0u8; 8192];
    let mut marked_ready = false;
    let exit = if initial_send_failed {
        ReadExit::SendFailed
    } else {
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break ReadExit::Eof,
                Ok(n) => {
                    if !marked_ready { marked_ready = true; hooks.on_first_read(); }
                    pacing.record_sent(n);
                    if !hooks.on_chunk(&buf[..n]) { break ReadExit::SendFailed; }
                    if !pacing.wait_for_window() { break ReadExit::Ending; }
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => break ReadExit::ReadErr,
            }
        }
    };

    hooks.drop_writer();
    match exit {
        ReadExit::Eof | ReadExit::ReadErr => {
            drop(reader);
            if exit == ReadExit::ReadErr { hooks.kill_child(); }
            let exit_code = hooks.wait_child();
            let removed = remove_active_session(sessions, id);
            let was_active = removed.is_some();
            drop(removed);
            PumpOutcome { exit, exit_code, was_active, notify_exit: !pacing.is_ending() }
        }
        ReadExit::SendFailed | ReadExit::Ending => {
            let notify_exit = exit == ReadExit::SendFailed && !pacing.is_ending();
            pacing.mark_ending();
            hooks.kill_child();
            let removed = remove_active_session(sessions, id);
            let was_active = removed.is_some();
            let fallback_drop = offload_session_drop(removed);
            drain_reader(reader.as_mut(), &mut buf);
            drop(reader);
            drop(fallback_drop);
            let exit_code = hooks.wait_child();
            PumpOutcome { exit, exit_code, was_active, notify_exit }
        }
    }
}

struct LiveHooks<S: SessionMeta + Send + 'static> {
    profile_id: String,
    slot: u32,
    events: Channel<InvokeResponseBody>,
    ready: Arc<AtomicBool>,
    pacing: Arc<PacingState>,
    writer: Option<Arc<Mutex<Box<dyn Write + Send>>>>,
    killer: Arc<Mutex<Box<dyn ChildKiller + Send + Sync>>>,
    child: Box<dyn Child + Send + Sync>,
    sessions: Arc<Mutex<HashMap<u32, S>>>,
    pending_typed: Arc<Mutex<HashMap<String, Vec<String>>>>,
}

impl<S: SessionMeta + Send + 'static> PumpHooks for LiveHooks<S> {
    fn on_first_read(&mut self) {
        let should_flush = self.slot == 0
            || (self.slot > 1
                && !self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
                    .values().any(|s| s.is_primary_for(&self.profile_id)));
        if !should_flush {
            self.ready.store(true, Ordering::Release);
        } else if let Some(writer) = &self.writer {
            flush_pending_typed(&self.pending_typed, &self.ready, &self.pacing, &self.profile_id, writer);
        }
    }

    fn on_chunk(&mut self, bytes: &[u8]) -> bool {
        self.events.send(InvokeResponseBody::Raw(bytes.to_vec())).is_ok()
    }

    fn drop_writer(&mut self) { self.writer = None; }
    fn kill_child(&mut self) { let _ = self.killer.lock().unwrap_or_else(PoisonError::into_inner).kill(); }
    fn wait_child(&mut self) -> Option<u32> { self.child.wait().ok().map(|s| s.exit_code()) }
}

pub(crate) fn spawn_reader_thread<S: SessionMeta + Send + 'static>(mut args: ReaderArgs<S>) {
    std::thread::spawn(move || {
        let mut initial_send_failed = false;
        if let Some(text) = args.greeting.take()
            && !text.is_empty()
        {
            let bytes = text.into_bytes();
            args.pacing.record_sent(bytes.len());
            if args.events.send(InvokeResponseBody::Raw(bytes)).is_err() {
                initial_send_failed = true;
            }
        }
        let (pacing, sessions) = (Arc::clone(&args.pacing), Arc::clone(&args.sessions));
        let mut hooks = LiveHooks {
            profile_id: args.profile_id, slot: args.slot, events: args.events,
            ready: args.ready, pacing: args.pacing, writer: Some(args.writer),
            killer: args.killer, child: args.child,
            sessions: Arc::clone(&sessions), pending_typed: args.pending_typed,
        };
        let outcome = pump_pty_reader(args.reader, &pacing, &sessions, args.id, initial_send_failed, &mut hooks);
        if outcome.notify_exit {
            let _ = hooks.events.send(InvokeResponseBody::Json(
                serde_json::to_string(&TerminalEvent::Exit { code: outcome.exit_code }).unwrap_or_default(),
            ));
            if outcome.was_active {
                let _ = args.app.emit(TERMINAL_ENDED_EVENT, &args.screen);
            }
        }
    });
}
