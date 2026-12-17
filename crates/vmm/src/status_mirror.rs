//! `status.json`, rewritten whole on every change of the status. Many changes come
//! from the guest at whatever rate it likes (two failure texts in turn, a browser
//! going up and down), and the app re-reads the file on each replace: a burst of
//! [`BURST`] writes goes out at once, beyond it the file is written at most every
//! [`EVERY`], always with the latest status (the last one is never lost while the
//! process lives; a process about to end writes it at once with [`Mirror::flush`]).
//! Every paced write happens under the pace's lock, so an older status never
//! lands after a newer one.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anclav_vmm_protocol::{VmStatus, write_json_atomic};

/// Writes that go out at once after a quiet time.
const BURST: u32 = 20;
/// The pace beyond a burst; also how fast the burst refills (one per pace).
const EVERY: Duration = Duration::from_millis(100);

#[derive(Debug)]
struct Pace {
    tokens: u32,
    refilled: Instant,
    /// The latest status not written yet.
    pending: Option<VmStatus>,
    /// A thread writes `pending` when its time comes.
    flushing: bool,
}

#[derive(Debug)]
pub(crate) struct Mirror {
    file: PathBuf,
    pace: Arc<Mutex<Pace>>,
    #[cfg(test)]
    pub(crate) written: Arc<std::sync::atomic::AtomicUsize>,
}

impl Mirror {
    pub(crate) fn new(file: PathBuf) -> Self {
        Self {
            file,
            pace: Arc::new(Mutex::new(Pace {
                tokens: BURST,
                refilled: Instant::now(),
                pending: None,
                flushing: false,
            })),
            #[cfg(test)]
            written: Arc::default(),
        }
    }

    /// Writes `s` now if the pace allows, otherwise when it does.
    pub(crate) fn write(&self, s: &VmStatus) {
        let mut pace = self.pace.lock().unwrap_or_else(PoisonError::into_inner);
        let earned = pace.refilled.elapsed().as_millis() / EVERY.as_millis();
        if earned > 0 {
            pace.tokens = BURST.min(pace.tokens.saturating_add(u32::try_from(earned).unwrap_or(BURST)));
            pace.refilled = Instant::now();
        }
        if pace.tokens > 0 && !pace.flushing {
            pace.tokens -= 1;
            drop(pace);
            self.put(s);
            return;
        }
        pace.pending = Some(s.clone());
        if pace.flushing {
            return;
        }
        pace.flushing = true;
        let (shared, file) = (Arc::clone(&self.pace), self.file.clone());
        #[cfg(test)]
        let written = Arc::clone(&self.written);
        let spawned = std::thread::Builder::new()
            .name("status-flush".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(EVERY);
                    let mut pace = shared.lock().unwrap_or_else(PoisonError::into_inner);
                    let Some(latest) = pace.pending.take() else {
                        pace.flushing = false;
                        return;
                    };
                    let _ = write_json_atomic(&file, &latest);
                    drop(pace);
                    #[cfg(test)]
                    written.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            });
        if spawned.is_err() {
            // No thread: written now rather than lost.
            pace.flushing = false;
            let latest = pace.pending.take();
            drop(pace);
            if let Some(latest) = latest {
                self.put(&latest);
            }
        }
    }

    /// Writes the status still waiting for its pace now: the process is about
    /// to end and the thread that would write it with it.
    pub(crate) fn flush(&self) {
        let mut pace = self.pace.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(latest) = pace.pending.take() {
            self.put(&latest);
        }
        drop(pace);
    }

    /// [`Mirror::flush`] that never waits: for a panic, whose thread may hold
    /// the pace's lock.
    pub(crate) fn try_flush(&self) {
        let mut pace = match self.pace.try_lock() {
            Ok(p) => p,
            Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return,
        };
        if let Some(latest) = pace.pending.take() {
            self.put(&latest);
        }
        drop(pace);
    }

    fn put(&self, s: &VmStatus) {
        let _ = write_json_atomic(&self.file, s);
        #[cfg(test)]
        self.written.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}
