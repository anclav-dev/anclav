use std::io::{Error, ErrorKind, Read, Result as IoResult};
use std::sync::atomic::AtomicUsize;
use std::sync::{Condvar, mpsc};

use super::*;
use crate::win_app::pty_io::{
    MAX_UNDRAWN_BYTES, PumpHooks, ReadExit, drain_pending_typed_to_writer, pump_pty_reader,
    remove_active_session,
};

struct NoopPtyHandle;
impl PtyHandle for NoopPtyHandle { fn resize_pty(&self, _size: PtySize) -> Result<(), String> { Ok(()) } }

#[derive(Debug)]
struct NoopKiller;
impl ChildKiller for NoopKiller {
    fn kill(&mut self) -> IoResult<()> { Ok(()) }
    fn clone_killer(&self) -> Box<dyn ChildKiller + Send + Sync> { Box::new(Self) }
}

struct GatedVecWriter { out: Arc<Mutex<Vec<u8>>>, gate: Option<Arc<(Mutex<bool>, Condvar)>> }

impl Write for GatedVecWriter {
    fn write(&mut self, buf: &[u8]) -> IoResult<usize> {
        if let Some(gate) = self.gate.take() {
            let mut open = gate.0.lock().unwrap_or_else(PoisonError::into_inner);
            while !*open { open = gate.1.wait(open).unwrap_or_else(PoisonError::into_inner); }
        }
        self.out.lock().unwrap_or_else(PoisonError::into_inner).extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> IoResult<()> { Ok(()) }
}

struct FailAfterOneWriter { writes: usize, end_on_fail: Option<Arc<PacingState>> }

impl Write for FailAfterOneWriter {
    fn write(&mut self, buf: &[u8]) -> IoResult<usize> {
        self.writes += 1;
        if self.writes > 1 {
            if let Some(p) = &self.end_on_fail { p.mark_ending(); }
            return Err(Error::new(ErrorKind::BrokenPipe, "closed"));
        }
        Ok(buf.len())
    }
    fn flush(&mut self) -> IoResult<()> { Ok(()) }
}

struct ChunkedPipeReader {
    rx: mpsc::Receiver<Vec<u8>>,
    pending: Vec<u8>,
    offset: usize,
    bytes_read: Arc<AtomicUsize>,
}

impl Read for ChunkedPipeReader {
    fn read(&mut self, buf: &mut [u8]) -> IoResult<usize> {
        while self.offset >= self.pending.len() {
            match self.rx.recv() {
                Ok(chunk) if chunk.is_empty() => {}
                Ok(chunk) => { self.pending = chunk; self.offset = 0; }
                Err(_) => return Ok(0),
            }
        }
        let avail = &self.pending[self.offset..];
        let n = avail.len().min(buf.len());
        buf[..n].copy_from_slice(&avail[..n]);
        self.offset += n;
        self.bytes_read.fetch_add(n, Ordering::AcqRel);
        Ok(n)
    }
}

struct MockHooks {
    delivered: Arc<AtomicUsize>,
    fail_send: bool,
    writer_drops: usize,
    kills: usize,
    waits: usize,
}

impl MockHooks {
    fn new(delivered: Arc<AtomicUsize>, fail_send: bool) -> Self {
        Self { delivered, fail_send, writer_drops: 0, kills: 0, waits: 0 }
    }
}

impl PumpHooks for MockHooks {
    fn on_first_read(&mut self) {}
    fn on_chunk(&mut self, bytes: &[u8]) -> bool {
        self.delivered.fetch_add(bytes.len(), Ordering::AcqRel);
        !self.fail_send
    }
    fn drop_writer(&mut self) { self.writer_drops += 1; }
    fn kill_child(&mut self) { self.kills += 1; }
    fn wait_child(&mut self) -> Option<u32> { self.waits += 1; Some(0) }
}

fn open_gate(gate: &(Mutex<bool>, Condvar)) {
    *gate.0.lock().unwrap_or_else(PoisonError::into_inner) = true;
    gate.1.notify_all();
}

fn make_test_session(
    profile_id: &str, slot: u32, ready: bool, out: Arc<Mutex<Vec<u8>>>, gate: Option<Arc<(Mutex<bool>, Condvar)>>,
) -> Arc<PtySession> {
    Arc::new(PtySession {
        profile_id: profile_id.to_owned(), slot, ready: Arc::new(AtomicBool::new(ready)),
        events: Arc::new(|_| {}), pacing: Arc::new(PacingState::default()),
        writer: Arc::new(Mutex::new(Box::new(GatedVecWriter { out, gate }))),
        master: Arc::new(Mutex::new(Box::new(NoopPtyHandle))),
        killer: Arc::new(Mutex::new(Box::new(NoopKiller))),
    })
}

#[test]
fn type_to_profile_buffers_when_no_pty_is_open() {
    let terms = WinTerminals::default();
    terms.type_to_profile("p1", "echo hi\n");
    terms.type_to_profile("p1", "ls\n");
    let queued = terms.pending_typed.lock().unwrap_or_else(PoisonError::into_inner).get("p1").cloned();
    assert_eq!(queued, Some(vec!["echo hi\n".to_owned(), "ls\n".to_owned()]));
}

#[test]
fn greeting_is_stored_by_profile_and_slot_when_not_open() {
    let terms = WinTerminals::default();
    terms.set_greeting("p1", Some(2), "hello tab 2");
    let stored = terms.pending_greetings.lock().unwrap_or_else(PoisonError::into_inner)
        .get(&("p1".to_owned(), 2)).cloned();
    assert_eq!(stored.as_deref(), Some("hello tab 2"));
}

#[test]
fn activity_touch_throttles_per_profile_to_thirty_seconds() {
    let terms = WinTerminals::default();
    let t0 = Instant::now();
    assert!(terms.claim_activity_touch("p1", t0));
    assert!(!terms.claim_activity_touch("p1", t0 + Duration::from_secs(10)));
    assert!(terms.claim_activity_touch("p2", t0 + Duration::from_secs(10)));
    assert!(terms.claim_activity_touch("p1", t0 + Duration::from_secs(30)));
}

#[test]
fn clear_profile_drops_only_target_queues_and_bumps_epochs() {
    let terms = WinTerminals::default();
    terms.type_to_profile("p1", "echo 1\n");
    terms.type_to_profile("p2", "echo 2\n");
    terms.set_greeting("p1", None, "hi p1");
    terms.set_greeting("p1", Some(2), "hi p1 tab 2");
    terms.set_greeting("p2", None, "hi p2");
    let now = Instant::now();
    assert!(terms.claim_activity_touch("p1", now) && terms.claim_activity_touch("p2", now));
    terms.clear_profile("p1");
    assert!(!terms.pending_typed.lock().unwrap_or_else(PoisonError::into_inner).contains_key("p1"));
    assert_eq!(
        terms.pending_typed.lock().unwrap_or_else(PoisonError::into_inner).get("p2"),
        Some(&vec!["echo 2\n".to_owned()])
    );
    let g = terms.pending_greetings.lock().unwrap_or_else(PoisonError::into_inner);
    assert!(g.keys().all(|(pid, _)| pid != "p1"));
    assert_eq!(g.get(&("p2".to_owned(), 0)).map(String::as_str), Some("hi p2"));
    drop(g);
    assert!(terms.claim_activity_touch("p1", now) && !terms.claim_activity_touch("p2", now));
    assert_eq!(terms.epochs.lock().unwrap_or_else(PoisonError::into_inner).profile_epochs.get("p1").copied(), Some(1));
    terms.close_all();
    let ep = terms.epochs.lock().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(ep.clear_epoch, 1);
    assert!(ep.profile_epochs.is_empty());
}

#[test]
fn slot_key_and_screen_name_match_primary_and_secondary_tabs() {
    assert_eq!((slot_key(None), slot_key(Some(0)), slot_key(Some(1)), slot_key(Some(2))), (0, 0, 0, 2));
    assert_eq!(screen_name("prof1", None), "prof1");
    assert_eq!(screen_name("prof1", Some(1)), "prof1");
    assert_eq!(screen_name("prof1", Some(3)), "prof1#3");
}

#[test]
fn pacing_blocks_above_window_and_wakes_on_ack_or_ending() {
    let pacing = Arc::new(PacingState::default());
    pacing.record_sent(MAX_UNDRAWN_BYTES + 1024);
    let p2 = Arc::clone(&pacing);
    let handle = std::thread::spawn(move || p2.wait_for_window());
    std::thread::sleep(Duration::from_millis(20));
    pacing.ack(MAX_UNDRAWN_BYTES);
    assert!(handle.join().expect("join"));

    pacing.record_sent(MAX_UNDRAWN_BYTES + 1024);
    let p3 = Arc::clone(&pacing);
    let handle2 = std::thread::spawn(move || p3.wait_for_window());
    std::thread::sleep(Duration::from_millis(20));
    pacing.mark_ending();
    assert!(!handle2.join().expect("join"));
}

#[test]
fn flush_pending_typed_preserves_fifo_order_with_concurrent_typing() {
    let pending = Arc::new(Mutex::new(HashMap::new()));
    {
        let mut map = pending.lock().unwrap_or_else(PoisonError::into_inner);
        push_pending_typed(&mut map, "p1", "first\n");
        push_pending_typed(&mut map, "p1", "second\n");
    }
    let (ready, pacing) = (Arc::new(AtomicBool::new(false)), Arc::new(PacingState::default()));
    let (captured, gate) = (Arc::new(Mutex::new(Vec::new())), Arc::new((Mutex::new(false), Condvar::new())));
    let writer: Arc<Mutex<Box<dyn Write + Send>>> = Arc::new(Mutex::new(Box::new(
        GatedVecWriter { out: Arc::clone(&captured), gate: Some(Arc::clone(&gate)) },
    )));
    flush_pending_typed(&pending, &ready, &pacing, "p1", &writer);

    {
        let mut map = pending.lock().unwrap_or_else(PoisonError::into_inner);
        assert!(!ready.load(Ordering::Acquire));
        push_pending_typed(&mut map, "p1", "third\n");
    }
    open_gate(&gate);
    let deadline = Instant::now() + Duration::from_secs(2);
    while !ready.load(Ordering::Acquire) && Instant::now() < deadline { std::thread::sleep(Duration::from_millis(2)); }
    assert!(ready.load(Ordering::Acquire));
    let final_bytes = captured.lock().unwrap_or_else(PoisonError::into_inner).clone();
    assert_eq!(String::from_utf8(final_bytes).expect("utf8"), "first\nsecond\nthird\n");
}

#[test]
fn drain_pending_typed_reprepends_only_when_session_not_ending() {
    let pending = Mutex::new(HashMap::new());
    {
        let mut map = pending.lock().unwrap_or_else(PoisonError::into_inner);
        for s in ["one\n", "two\n", "three\n"] { push_pending_typed(&mut map, "p1", s); }
    }
    let (ready, pacing) = (AtomicBool::new(false), PacingState::default());
    let writer: Mutex<Box<dyn Write + Send>> =
        Mutex::new(Box::new(FailAfterOneWriter { writes: 0, end_on_fail: None }));
    drain_pending_typed_to_writer(&pending, &ready, &pacing, "p1", &writer);
    assert!(!ready.load(Ordering::Acquire));
    assert_eq!(
        pending.lock().unwrap_or_else(PoisonError::into_inner).get("p1").cloned(),
        Some(vec!["two\n".to_owned(), "three\n".to_owned()])
    );
    let ending_pacing = Arc::new(PacingState::default());
    let writer2: Mutex<Box<dyn Write + Send>> = Mutex::new(Box::new(FailAfterOneWriter {
        writes: 0,
        end_on_fail: Some(Arc::clone(&ending_pacing)),
    }));
    drain_pending_typed_to_writer(&pending, &ready, &ending_pacing, "p1", &writer2);
    assert!(pending.lock().unwrap_or_else(PoisonError::into_inner).get("p1").is_none());
}

#[test]
fn remove_active_session_drops_value_after_releasing_sessions_lock() {
    struct LockProbe { sessions: Arc<Mutex<HashMap<u32, Self>>>, lock_free_on_drop: Arc<AtomicBool> }
    impl Drop for LockProbe {
        fn drop(&mut self) {
            if self.sessions.try_lock().is_ok() { self.lock_free_on_drop.store(true, Ordering::Release); }
        }
    }
    let sessions: Arc<Mutex<HashMap<u32, LockProbe>>> = Arc::new(Mutex::new(HashMap::new()));
    let (first_free, second_free) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    {
        let mut guard = sessions.lock().unwrap_or_else(PoisonError::into_inner);
        guard.insert(1, LockProbe { sessions: Arc::clone(&sessions), lock_free_on_drop: Arc::clone(&first_free) });
        guard.insert(2, LockProbe { sessions: Arc::clone(&sessions), lock_free_on_drop: Arc::clone(&second_free) });
    }
    let removed = remove_active_session(&sessions, 1);
    assert!(removed.is_some() && !first_free.load(Ordering::Acquire));
    drop(removed);
    assert!(first_free.load(Ordering::Acquire));
    assert!(remove_active_session(&sessions, 1).is_none());
    let _ = remove_active_session(&sessions, 2);
    assert!(second_free.load(Ordering::Acquire));
}

#[test]
fn pacing_blocked_reader_drains_remaining_pipe_bytes_to_eof_on_ending() {
    let (tx, rx) = mpsc::channel();
    let (bytes_read, delivered) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let (pacing, sessions) = (Arc::new(PacingState::default()), Arc::new(Mutex::new(HashMap::<u32, u8>::new())));

    let (r_bytes, r_deliv, p2, s2) = (Arc::clone(&bytes_read), Arc::clone(&delivered), Arc::clone(&pacing), Arc::clone(&sessions));
    let handle = std::thread::spawn(move || {
        let reader = Box::new(ChunkedPipeReader { rx, pending: Vec::new(), offset: 0, bytes_read: r_bytes });
        let mut hooks = MockHooks::new(r_deliv, false);
        let outcome = pump_pty_reader(reader, &p2, &s2, 1, false, &mut hooks);
        (outcome, hooks.writer_drops, hooks.kills, hooks.waits)
    });

    let initial = MAX_UNDRAWN_BYTES + 16 * 1024;
    tx.send(vec![b'a'; initial]).expect("send initial");
    let deadline = Instant::now() + Duration::from_secs(2);
    while delivered.load(Ordering::Acquire) <= MAX_UNDRAWN_BYTES && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(delivered.load(Ordering::Acquire) > MAX_UNDRAWN_BYTES);

    for _ in 0..3 { tx.send(vec![b'z'; 4096]).expect("send tail"); }
    drop(tx);
    let total = initial + 3 * 4096;
    std::thread::sleep(Duration::from_millis(15));
    assert!(bytes_read.load(Ordering::Acquire) < total, "reader must block on pacing before ending");

    pacing.mark_ending();
    let (outcome, writer_drops, kills, waits) = handle.join().expect("join");
    assert_eq!((outcome.exit, outcome.notify_exit), (ReadExit::Ending, false));
    assert_eq!((writer_drops, kills, waits), (1, 1, 1));
    assert_eq!(bytes_read.load(Ordering::Acquire), total);
    assert!(delivered.load(Ordering::Acquire) < total);
}

#[test]
fn send_failed_offloads_session_drop_and_drains_remaining_pipe_bytes() {
    struct FlushOnDrop {
        tx: Option<mpsc::Sender<Vec<u8>>>,
        sessions: Arc<Mutex<HashMap<u32, Self>>>,
        dropped_on_worker: Arc<AtomicBool>,
        lock_free_on_drop: Arc<AtomicBool>,
    }
    impl Drop for FlushOnDrop {
        fn drop(&mut self) {
            if std::thread::current().name() == Some("anclav-pty-drop") {
                self.dropped_on_worker.store(true, Ordering::Release);
            }
            if self.sessions.try_lock().is_ok() { self.lock_free_on_drop.store(true, Ordering::Release); }
            if let Some(tx) = self.tx.take() { let _ = tx.send(vec![b'f'; 2048]); }
        }
    }

    let (tx, rx) = mpsc::channel();
    tx.send(vec![b'a'; 1024]).expect("send initial");
    let sessions: Arc<Mutex<HashMap<u32, FlushOnDrop>>> = Arc::new(Mutex::new(HashMap::new()));
    let (dropped_on_worker, lock_free_on_drop) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    sessions.lock().unwrap_or_else(PoisonError::into_inner).insert(42, FlushOnDrop {
        tx: Some(tx),
        sessions: Arc::clone(&sessions),
        dropped_on_worker: Arc::clone(&dropped_on_worker),
        lock_free_on_drop: Arc::clone(&lock_free_on_drop),
    });
    let (bytes_read, delivered) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let pacing = PacingState::default();
    let reader = Box::new(ChunkedPipeReader { rx, pending: Vec::new(), offset: 0, bytes_read: Arc::clone(&bytes_read) });
    let mut hooks = MockHooks::new(delivered, true);
    let outcome = pump_pty_reader(reader, &pacing, &sessions, 42, false, &mut hooks);

    assert_eq!((outcome.exit, outcome.was_active, outcome.notify_exit), (ReadExit::SendFailed, true, true));
    assert_eq!((hooks.writer_drops, hooks.kills, hooks.waits), (1, 1, 1));
    assert!(dropped_on_worker.load(Ordering::Acquire) && lock_free_on_drop.load(Ordering::Acquire));
    assert_eq!(bytes_read.load(Ordering::Acquire), 1024 + 2048);
}

#[tokio::test]
async fn type_to_profile_drains_pending_fifo_on_ready_secondary_after_primary_closes() {
    let terms = WinTerminals::default();
    let (primary_out, secondary_out) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(Vec::new())));
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let primary = make_test_session("p1", 0, false, Arc::clone(&primary_out), None);
    let secondary = make_test_session("p1", 2, true, Arc::clone(&secondary_out), Some(Arc::clone(&gate)));
    let secondary_ready = Arc::clone(&secondary.ready);
    {
        let mut guard = terms.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        guard.insert(1, primary);
        guard.insert(2, secondary);
    }

    terms.type_to_profile("p1", "first\n");
    terms.type_to_profile("p1", "second\n");
    assert!(primary_out.lock().unwrap_or_else(PoisonError::into_inner).is_empty());
    assert!(secondary_out.lock().unwrap_or_else(PoisonError::into_inner).is_empty());

    terms.close(1);
    terms.type_to_profile("p1", "third\n");
    assert!(!secondary_ready.load(Ordering::Acquire), "must mark secondary not-ready while draining");
    terms.type_to_profile("p1", "fourth\n");

    open_gate(&gate);
    let deadline = Instant::now() + Duration::from_secs(2);
    while !secondary_ready.load(Ordering::Acquire) && Instant::now() < deadline { std::thread::sleep(Duration::from_millis(2)); }
    assert!(secondary_ready.load(Ordering::Acquire));
    assert!(terms.pending_typed.lock().unwrap_or_else(PoisonError::into_inner).get("p1").is_none());
    let written = secondary_out.lock().unwrap_or_else(PoisonError::into_inner).clone();
    assert_eq!(String::from_utf8(written).expect("utf8"), "first\nsecond\nthird\nfourth\n");
    assert!(primary_out.lock().unwrap_or_else(PoisonError::into_inner).is_empty());
}

#[test]
fn commit_session_rejects_when_not_live_or_epoch_bumped() {
    let (terms, out, live) = (WinTerminals::default(), Arc::new(Mutex::new(Vec::new())), AtomicBool::new(false));
    let ep0 = terms.snapshot_open_epoch("p1");
    let mk = || make_test_session("p1", 0, false, Arc::clone(&out), None);
    assert!(matches!(terms.commit_session(1, "p1", 0, ep0, || live.load(Ordering::Acquire), mk()), CommitSession::Stale(_)));
    live.store(true, Ordering::Release);
    terms.clear_profile("p1");
    assert!(matches!(terms.commit_session(2, "p1", 0, ep0, || live.load(Ordering::Acquire), mk()), CommitSession::Stale(_)));
    let ep1 = terms.snapshot_open_epoch("p1");
    assert!(matches!(terms.commit_session(3, "p1", 0, ep1, || live.load(Ordering::Acquire), mk()), CommitSession::Committed { .. }));
    assert_eq!(terms.sessions.lock().unwrap_or_else(PoisonError::into_inner).keys().copied().collect::<Vec<_>>(), vec![3]);
}
