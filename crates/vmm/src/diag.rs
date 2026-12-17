//! The VMM's own diagnostics (`vmm.log`, its stderr). Much of what it reports
//! is provoked by the guest (a refused host build, a malformed request, libkrun's
//! warnings about a misbehaving device), so the file is a [`BoundedLog`]: our own
//! lines go to it directly, cut to [`LINE_MAX`], and everything else written to
//! stderr or stdout (libkrun, a panic message, a child process) reaches it through
//! a pipe drained by a thread of its own.

use std::fs::File;
use std::io::Read;
use std::os::fd::OwnedFd;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Instant;

use crate::bounded_log::BoundedLog;

/// One diagnostic line is cut to this many bytes: a guest-supplied argument of
/// up to 64 KiB in a refusal must not push everything else out of the log.
pub(crate) const LINE_MAX: usize = 512;
/// What the drain reads from the pipe at once.
const DRAIN_CHUNK: usize = 16 * 1024;

static LOG: OnceLock<Arc<Mutex<BoundedLog>>> = OnceLock::new();

/// Writes one line of ours, prefixed with the program's name and cut to
/// [`LINE_MAX`]; straight to stderr until [`capture`] ran.
pub(crate) fn line(text: &str) {
    let line = format_line(text);
    #[cfg(test)]
    WRITTEN.with(|written| written.borrow_mut().push(line.clone()));
    match LOG.get() {
        Some(log) => log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .write(line.as_bytes(), Instant::now()),
        None => eprint!("{line}"),
    }
}

#[cfg(test)]
thread_local! {
    /// The lines this test thread wrote, for tests of what the log keeps.
    static WRITTEN: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The lines this test thread wrote so far (the host build bridge's tests read them).
#[cfg(all(test, target_os = "macos"))]
pub(crate) fn written() -> Vec<String> {
    WRITTEN.with(|written| written.borrow().clone())
}

/// `anclav-vmm: <text>` cut to [`LINE_MAX`] on a character boundary, one line.
pub(crate) fn format_line(text: &str) -> String {
    let mut end = text.len().min(LINE_MAX);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let cut = if end < text.len() { " […]" } else { "" };
    let one_line = text[..end].replace(['\n', '\r'], " ");
    format!("anclav-vmm: {one_line}{cut}\n")
}

/// Formats like `eprintln!` into [`line`].
macro_rules! diag {
    ($($arg:tt)*) => {
        $crate::diag::line(&format!($($arg)*))
    };
}
pub(crate) use diag;

/// From here on the file the runtime gave as stderr is a [`BoundedLog`]: stderr
/// and stdout become a pipe that a thread drains into it. On any failure the
/// process keeps writing to the file directly, as before.
pub(crate) fn capture() {
    if let Err(e) = try_capture() {
        eprintln!("anclav-vmm: the log stays unbounded: {e}");
    }
}

fn try_capture() -> std::io::Result<()> {
    let file = File::from(rustix::io::fcntl_dupfd_cloexec(rustix::stdio::stderr(), 0)?);
    let log = Arc::new(Mutex::new(BoundedLog::standard(file)));
    let (read, write) = rustix::pipe::pipe()?;
    // Programs the VMM starts inherit stderr (the write end), never the read end.
    rustix::io::fcntl_setfd(&read, rustix::io::FdFlags::CLOEXEC)?;
    let drained = Arc::clone(&log);
    std::thread::Builder::new()
        .name("vmm-log".into())
        .spawn(move || drain(read, &drained))?;
    rustix::stdio::dup2_stdout(&write)?;
    rustix::stdio::dup2_stderr(&write)?;
    // Set once, from `main` before any other thread runs.
    let _ = LOG.set(log);
    Ok(())
}

/// Copies what the pipe brings into `log` until every writer closed it.
pub(crate) fn drain(read: OwnedFd, log: &Mutex<BoundedLog>) {
    let mut pipe = File::from(read);
    let mut buf = vec![0u8; DRAIN_CHUNK];
    loop {
        match pipe.read(&mut buf) {
            Ok(0) => return,
            Ok(n) => log
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .write(&buf[..n], Instant::now()),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_cut_to_its_limit_on_a_character_boundary_and_stays_one_line() {
        let long = "é".repeat(LINE_MAX);
        let line = format_line(&long);
        assert!(line.len() <= LINE_MAX + "anclav-vmm: ".len() + " […]\n".len());
        assert!(line.ends_with(" […]\n"));
        assert_eq!(format_line("a\nb"), "anclav-vmm: a b\n");
    }
}
