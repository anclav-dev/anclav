//! A log file the guest can write to (its console, or the VMM's own diagnostics,
//! which a guest can provoke) that never grows past a fixed size and never takes
//! more than a fixed write rate: a guest flooding it cannot fill the Mac's disk or
//! wear its SSD. When the file reaches its cap it starts over with the newest
//! bytes it held (kept in memory, since the file may be open write-only); output
//! beyond the rate budget is dropped and the gap is marked in the file.

use std::fs::File;
use std::io::{self, Write};
use std::time::Instant;

/// How large a log may get. The boot console is tens of KiB, so this keeps every
/// normal boot whole.
pub(crate) const LOG_CAP: u64 = 1024 * 1024;
/// The newest bytes a log keeps when it starts over (also its memory cost).
pub(crate) const LOG_KEEP: usize = 128 * 1024;
/// Sustained bytes per second a log accepts: far above what a healthy guest
/// prints, low enough that a flood costs the disk next to nothing.
pub(crate) const LOG_RATE: u64 = 4 * 1024;
/// Bytes a log accepts at once before the rate applies: a whole boot's output.
pub(crate) const LOG_BURST: u64 = 512 * 1024;

/// A token bucket: `rate` bytes a second, at most `burst` saved up.
#[derive(Debug)]
pub(crate) struct Budget {
    rate: u64,
    burst: u64,
    tokens: u64,
    at: Instant,
}

impl Budget {
    pub(crate) fn new(rate: u64, burst: u64, now: Instant) -> Self {
        Self {
            rate,
            burst,
            tokens: burst,
            at: now,
        }
    }

    /// How many of `want` bytes may be written at `now`; those are spent.
    pub(crate) fn take(&mut self, want: usize, now: Instant) -> usize {
        let elapsed = now.saturating_duration_since(self.at);
        let earned = u64::try_from(elapsed.as_millis().saturating_mul(u128::from(self.rate)) / 1000)
            .unwrap_or(u64::MAX);
        if earned > 0 {
            self.tokens = self.tokens.saturating_add(earned).min(self.burst);
            self.at = now;
        }
        let granted = self.tokens.min(u64::try_from(want).unwrap_or(u64::MAX));
        self.tokens -= granted;
        usize::try_from(granted).unwrap_or(want)
    }
}

/// A log file of at most `cap` bytes, written at most at its budget's rate.
#[derive(Debug)]
pub(crate) struct BoundedLog {
    file: File,
    len: u64,
    cap: u64,
    keep: usize,
    /// The newest bytes written, at most twice `keep` (trimmed to `keep`).
    tail: Vec<u8>,
    budget: Budget,
    dropped: u64,
}

impl BoundedLog {
    /// Writes to `file` from its end; what it already holds counts against `cap`.
    pub(crate) fn new(file: File, cap: u64, keep: usize, budget: Budget) -> Self {
        let len = file.metadata().map_or(0, |m| m.len());
        Self {
            file,
            len,
            cap,
            keep: keep.min(usize::try_from(cap / 2).unwrap_or(keep)),
            tail: Vec::new(),
            budget,
            dropped: 0,
        }
    }

    /// The usual log: [`LOG_CAP`], [`LOG_KEEP`], [`LOG_RATE`] with [`LOG_BURST`].
    pub(crate) fn standard(file: File) -> Self {
        Self::new(
            file,
            LOG_CAP,
            LOG_KEEP,
            Budget::new(LOG_RATE, LOG_BURST, Instant::now()),
        )
    }

    /// Appends what the budget allows of `bytes`; a write error is dropped (a log
    /// must never stop the machine).
    pub(crate) fn write(&mut self, bytes: &[u8], now: Instant) {
        let allowed = self.budget.take(bytes.len(), now);
        if allowed < bytes.len() {
            self.dropped = self
                .dropped
                .saturating_add(u64::try_from(bytes.len() - allowed).unwrap_or(u64::MAX));
        }
        if allowed == 0 {
            return;
        }
        if self.dropped > 0 && allowed == bytes.len() {
            let mark = format!("\n[{} bytes of output dropped]\n", self.dropped);
            self.dropped = 0;
            self.append(mark.as_bytes());
        }
        self.append(&bytes[..allowed]);
    }

    fn append(&mut self, bytes: &[u8]) {
        let incoming = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        if self.len.saturating_add(incoming) > self.cap {
            self.start_over();
        }
        // A single write larger than the whole log keeps only its newest part.
        let fit = usize::try_from(self.cap.saturating_sub(self.len)).unwrap_or(usize::MAX);
        let bytes = &bytes[bytes.len().saturating_sub(fit)..];
        if self.file.write_all(bytes).is_ok() {
            self.len += u64::try_from(bytes.len()).unwrap_or(0);
        }
        self.tail.extend_from_slice(bytes);
        if self.tail.len() > 2 * self.keep {
            self.tail.drain(..self.tail.len() - self.keep);
        }
    }

    /// Empties the file and writes back its newest `keep` bytes.
    fn start_over(&mut self) {
        let keep_from = self.tail.len().saturating_sub(self.keep);
        self.tail.drain(..keep_from);
        // Writes go to the end the file has (`O_APPEND`) or to the cursor: reset both.
        if self.file.set_len(0).is_err() || io::Seek::rewind(&mut self.file).is_err() {
            return;
        }
        self.len = 0;
        if self.file.write_all(&self.tail).is_ok() {
            self.len = u64::try_from(self.tail.len()).unwrap_or(0);
        }
    }
}

#[cfg(test)]
#[path = "bounded_log_tests.rs"]
mod tests;
