//! The agents' request journal of this machine (ADR 0025): the network's records
//! read on a thread of their own (decoded, parsed, redacted), kept in a bounded
//! ring in memory and, when the profile keeps it, appended to `journal.jsonl` in
//! the run directory; served on the control socket.

use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::UNIX_EPOCH;

use anclav_domain::{
    Endpoint, JournalEntry, Outcome, Redactor, SecretVar, Seen, journal_record_with, provider_of,
};
use anclav_net::{BODY_READ, Kind, Passed, Record, decode};
use anclav_vmm_protocol::{
    ControlRequest, ControlResponse, JOURNAL_FILE, JOURNAL_ROWS, older_journal, read_journal,
};

/// Bodies kept in all; past it the oldest rows lose theirs first.
const BODIES: usize = 64 * 1024 * 1024;
/// The file is moved aside at this size (one older file kept): at most twice it.
const FILE_HALF: u64 = 32 * 1024 * 1024;

/// Open append handle and tracked size for `journal.jsonl`, reopened only on
/// first write, rotation at `rotate_at`, or after a clear.
#[derive(Debug)]
struct KeptFile {
    path: PathBuf,
    handle: Option<fs::File>,
    bytes: u64,
    rotate_at: u64,
}

impl KeptFile {
    fn new(path: PathBuf, rotate_at: u64) -> Self {
        let bytes = fs::metadata(&path).map_or(0, |m| m.len());
        Self {
            path,
            handle: None,
            bytes,
            rotate_at,
        }
    }

    fn append(&mut self, e: &JournalEntry) -> std::io::Result<()> {
        if self
            .handle
            .as_ref()
            .is_some_and(|file| file.metadata().is_ok_and(|m| m.nlink() == 0))
        {
            self.handle = None;
            self.bytes = 0;
        }
        if self.bytes > self.rotate_at {
            self.handle = None;
            if self.path.exists() {
                fs::rename(&self.path, older_journal(&self.path))?;
            }
            self.bytes = 0;
        }
        let mut line = serde_json::to_vec(e).map_err(std::io::Error::other)?;
        line.push(b'\n');
        if self.handle.is_none() {
            // The person's only, as everything in the run directory.
            let file = OpenOptions::new()
                .create(true)
                .append(true)
                .mode(0o600)
                .open(&self.path)?;
            self.bytes = file.metadata().map_or(0, |m| m.len());
            self.handle = Some(file);
        }
        if let Some(file) = self.handle.as_mut() {
            if let Err(err) = file.write_all(&line) {
                self.handle = None;
                return Err(err);
            }
            self.bytes = self
                .bytes
                .saturating_add(u64::try_from(line.len()).unwrap_or(u64::MAX));
        }
        Ok(())
    }

    fn clear(&mut self) {
        self.handle = None;
        self.bytes = 0;
        let _ = fs::remove_file(&self.path);
        let _ = fs::remove_file(older_journal(&self.path));
    }
}

#[derive(Debug, Default)]
struct Ring {
    rows: VecDeque<JournalEntry>,
    next: u64,
    bodies: usize,
    kept: Option<KeptFile>,
}

impl Ring {
    fn push(&mut self, mut e: JournalEntry) {
        self.next += 1;
        e.row.id = self.next;
        self.bodies += e.body_bytes();
        self.rows.push_back(e);
        while self.rows.len() > JOURNAL_ROWS {
            if let Some(old) = self.rows.pop_front() {
                self.bodies = self.bodies.saturating_sub(old.body_bytes());
            }
        }
        for old in &mut self.rows {
            if self.bodies <= BODIES {
                break;
            }
            self.bodies = self.bodies.saturating_sub(old.drop_bodies());
        }
    }
}

#[derive(Debug)]
struct OwnSecrets {
    values: Vec<String>,
    redactor: Arc<Redactor>,
}

impl Default for OwnSecrets {
    fn default() -> Self {
        Self {
            values: Vec::new(),
            redactor: Arc::new(Redactor::default()),
        }
    }
}

/// The journal of a running machine.
#[derive(Debug)]
pub struct Journal {
    ring: Mutex<Ring>,
    /// The guest trusts the authority, so connections are read.
    pub trusted: Arc<AtomicBool>,
    /// The values of the profile's keys and secret variables, this run's and
    /// any set since, with a cached redactor rebuilt only when secrets change.
    own: Mutex<OwnSecrets>,
}

/// Records waiting to be read at most; past them the network drops them (the
/// journal misses rows, the connections lose nothing).
const QUEUED: usize = 256;

impl Journal {
    /// A journal, with the rows a kept file has from before; a file from a run
    /// that kept it goes when this one does not. `own`: the session secrets.
    pub fn new(run_dir: &Path, keep: bool, own: &[SecretVar]) -> Self {
        Self::with_rotate_at(run_dir, keep, own, FILE_HALF)
    }

    fn with_rotate_at(run_dir: &Path, keep: bool, own: &[SecretVar], rotate_at: u64) -> Self {
        let file = keep.then(|| run_dir.join(JOURNAL_FILE));
        if !keep {
            let f = run_dir.join(JOURNAL_FILE);
            let _ = fs::remove_file(older_journal(&f));
            let _ = fs::remove_file(f);
        }
        let mut ring = Ring::default();
        if let Some(f) = file {
            for e in read_kept(&f) {
                ring.next = ring.next.max(e.row.id.saturating_sub(1));
                ring.push(e);
            }
            ring.kept = Some(KeptFile::new(f, rotate_at));
        }
        Self {
            ring: Mutex::new(ring),
            trusted: Arc::new(AtomicBool::new(false)),
            own: Mutex::new(OwnSecrets::default()),
        }
        .with_own(own)
    }

    /// The journal of the machine `spec` describes, shared. A provisioning
    /// boot leaves any kept journal file untouched.
    pub fn of(run_dir: &Path, spec: &anclav_vmm_protocol::VmSpec, own: &[SecretVar]) -> Arc<Self> {
        if spec.boot == anclav_guest_protocol::BootMode::Provision {
            return Arc::new(Self {
                ring: Mutex::new(Ring::default()),
                trusted: Arc::new(AtomicBool::new(false)),
                own: Mutex::new(OwnSecrets::default()),
            });
        }
        Arc::new(Self::new(&spec.records_in(run_dir), spec.journal.keep, own))
    }

    fn with_own(self, own: &[SecretVar]) -> Self {
        self.add_own(own);
        self
    }

    /// Secret values set while the machine runs.
    pub fn add_own(&self, secrets: &[SecretVar]) {
        let mut own = self.own.lock().unwrap_or_else(PoisonError::into_inner);
        let mut changed = false;
        for s in secrets {
            let v = s.value.expose().to_owned();
            if !own.values.contains(&v) {
                own.values.push(v);
                changed = true;
            }
        }
        if changed {
            own.redactor = Arc::new(Redactor::new(own.values.iter().cloned()));
        }
    }

    fn redactor(&self) -> Arc<Redactor> {
        Arc::clone(&self.own.lock().unwrap_or_else(PoisonError::into_inner).redactor)
    }

    fn ring(&self) -> std::sync::MutexGuard<'_, Ring> {
        self.ring.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Where the network sends its records: read on a thread of their own, so
    /// the network's thread never parses a body.
    pub fn sink(
        self: &Arc<Self>,
        endpoints: Vec<Endpoint>,
        idle: Option<Arc<crate::idle::Idle>>,
    ) -> std::io::Result<anclav_net::RecordSink> {
        let (tx, rx): (SyncSender<Record>, Receiver<Record>) = sync_channel(QUEUED);
        let me = Arc::clone(self);
        std::thread::Builder::new()
            .name("journal".into())
            .spawn(move || {
                for r in rx {
                    let redactor = me.redactor();
                    me.add(entry(&r, &endpoints, &redactor));
                    if let Some(ref idle) = idle {
                        idle.touch(anclav_domain::IdleReason::Network);
                    }
                }
            })?;
        let tx = Mutex::new(tx);
        Ok(Arc::new(move |r| {
            // Never waits: a full queue loses the record, never the network's time.
            let _ = tx.lock().unwrap_or_else(PoisonError::into_inner).try_send(r);
        }))
    }

    fn add(&self, e: JournalEntry) {
        let mut ring = self.ring();
        ring.push(e);
        let Ring { rows, kept, .. } = &mut *ring;
        if let Some(file) = kept.as_mut()
            && let Some(latest) = rows.back()
            && let Err(err) = file.append(latest)
        {
            crate::diag::diag!("keep the journal: {err}");
        }
    }

    /// Answers the control socket's journal requests.
    pub fn answer(&self, req: &ControlRequest) -> ControlResponse {
        match *req {
            ControlRequest::Journal { after } => ControlResponse::Journal {
                reading: self.trusted.load(Ordering::Acquire),
                rows: self
                    .ring()
                    .rows
                    .iter()
                    .filter(|e| e.row.id > after)
                    .map(|e| e.row.clone())
                    .collect(),
            },
            ControlRequest::JournalEntry { id } => ControlResponse::JournalEntry {
                entry: self
                    .ring()
                    .rows
                    .iter()
                    .find(|e| e.row.id == id)
                    .cloned()
                    .map(Box::new),
            },
            ControlRequest::JournalClear => {
                let mut ring = self.ring();
                ring.rows.clear();
                ring.bodies = 0;
                if let Some(file) = ring.kept.as_mut() {
                    file.clear();
                }
                ControlResponse::Journal {
                    reading: self.trusted.load(Ordering::Acquire),
                    rows: Vec::new(),
                }
            }
            _ => ControlResponse::Error {
                message: "not a journal request".into(),
            },
        }
    }
}

/// The rows of a kept journal, the last [`JOURNAL_ROWS`].
pub fn read_kept(f: &Path) -> Vec<JournalEntry> {
    read_journal(f, JOURNAL_ROWS)
}

fn millis(t: std::time::SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// A record of the network as a journal entry: bodies decoded, read, redacted.
fn entry(r: &Record, endpoints: &[Endpoint], redactor: &Redactor) -> JournalEntry {
    let mut seen = Seen {
        at_ms: millis(r.at),
        duration_ms: u64::try_from(r.duration.as_millis()).unwrap_or(u64::MAX),
        host: &r.host,
        provider: provider_of(&r.host, endpoints),
        sent: r.sent,
        received: r.received,
        ..Seen::default()
    };
    let (req, resp);
    match &r.kind {
        Kind::Exchange(ex) => {
            let coding = |h: &anclav_net::Head| h.header("content-encoding").map(str::to_owned);
            req = decode(coding(&ex.request).as_deref(), &ex.request_body, BODY_READ);
            let answer = ex.response.as_ref();
            resp = decode(answer.and_then(coding).as_deref(), &ex.response_body, BODY_READ);
            seen.method = &ex.request.method;
            seen.path = &ex.request.path;
            seen.request_headers = &ex.request.headers;
            seen.request_body = &req.0;
            seen.request_cut = ex.request_cut || req.1;
            seen.status = answer.map(|h| h.status);
            seen.response_headers = answer.map_or(&[], |h| h.headers.as_slice());
            seen.response_body = &resp.0;
            seen.response_cut = ex.response_cut || resp.1;
            if !ex.complete && seen.status != Some(101) {
                seen.outcome = Some(Outcome::Broken);
            }
        }
        Kind::Passed(why) => {
            seen.outcome = Some(Outcome::Passed);
            seen.note = Some(match why {
                Passed::ByList => "listed",
                Passed::NotTrusted => "not-trusted",
                Passed::Protocol => "protocol",
                Passed::Refused => "refused",
                Passed::Unverified => "private",
                Passed::Browser => "browser",
            });
        }
        Kind::Refused => seen.outcome = Some(Outcome::Refused),
        Kind::Unverified(_) => {
            seen.outcome = Some(Outcome::Broken);
            seen.note = Some("unverified");
        }
        Kind::Failed(_) => {
            seen.outcome = Some(Outcome::Broken);
            seen.note = Some("failed");
        }
    }
    journal_record_with(&seen, redactor)
}

/// A row's summary as the list shows it, for tests.
#[cfg(test)]
pub fn rows(j: &Journal) -> Vec<anclav_domain::JournalRow> {
    j.ring().rows.iter().map(|e| e.row.clone()).collect()
}

#[cfg(test)]
#[path = "journal_tests.rs"]
mod tests;
