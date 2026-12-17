//! The guest's console (`hvc0`). libkrun writes it to a path it opens itself, and
//! whatever runs as root in the guest decides how much it prints, so libkrun gets
//! a pipe (as `/dev/fd/<n>`, which opens the same pipe) and a thread of ours
//! drains it into `console.log`, a [`BoundedLog`]: a guest flooding its console
//! cannot fill the Mac's disk.

use std::fs::{self, OpenOptions};
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread::JoinHandle;

use anclav_vmm_protocol::CONSOLE_LOG;
use anyhow::{Context, Result};

use crate::bounded_log::BoundedLog;
use crate::krun::Krun;

/// `console.log` is the person's only: owner read and write.
const CONSOLE_LOG_MODE: u32 = 0o600;

/// The pipe libkrun writes the console to.
#[derive(Debug)]
pub(crate) struct ConsoleSink {
    /// Kept open for the machine's life: libkrun opens its own descriptor of
    /// the pipe only when the machine starts.
    _writer: OwnedFd,
    path: PathBuf,
}

impl ConsoleSink {
    /// Makes `<records>/console.log` afresh (never through a link) and starts
    /// draining the pipe into it, on the returned thread: it ends once every
    /// writer closed the pipe (the machine's process ending, in practice).
    pub(crate) fn start(records: &Path) -> Result<(Self, JoinHandle<()>)> {
        let log_path = records.join(CONSOLE_LOG);
        let _ = fs::remove_file(&log_path);
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(CONSOLE_LOG_MODE)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&log_path)
            .with_context(|| format!("create {}", log_path.display()))?;
        let (read, write) = rustix::pipe::pipe().context("make the console pipe")?;
        for end in [&read, &write] {
            rustix::io::fcntl_setfd(end, rustix::io::FdFlags::CLOEXEC)
                .context("keep the console pipe ours")?;
        }
        let log = Mutex::new(BoundedLog::standard(file));
        let drain = std::thread::Builder::new()
            .name("console".into())
            .spawn(move || crate::diag::drain(read, &log))
            .context("start the console thread")?;
        let sink = Self {
            path: PathBuf::from(format!("/dev/fd/{}", write.as_raw_fd())),
            _writer: write,
        };
        Ok((sink, drain))
    }

    /// What libkrun opens to write the console.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
}

/// The console as the VMM keeps it, with the debug build's local stream of it.
#[derive(Debug)]
pub(crate) struct Console {
    _sink: ConsoleSink,
    #[cfg(debug_assertions)]
    _debug: Option<crate::debug_console::DebugConsole>,
}

/// Points libkrun's console at a fresh [`ConsoleSink`] writing into `records`
/// (the profile's records folder: inside its container when it is encrypted).
pub(crate) fn setup(krun: &Krun, run_dir: &Path, records: &Path) -> Result<Console> {
    // The drain runs for the process's life.
    let (sink, _drain) = ConsoleSink::start(records)?;
    krun.console_to(sink.path())?;
    // Only a debug build's console socket lives in the run folder.
    #[cfg(not(debug_assertions))]
    let _ = run_dir;
    Ok(Console {
        _sink: sink,
        #[cfg(debug_assertions)]
        _debug: debug_stream(run_dir, &records.join(CONSOLE_LOG)),
    })
}

#[cfg(debug_assertions)]
fn debug_stream(run_dir: &Path, console_log: &Path) -> Option<crate::debug_console::DebugConsole> {
    if !crate::debug_console::is_enabled() {
        return None;
    }
    crate::debug_console::DebugConsole::start(run_dir, console_log)
        .map_err(|e| crate::diag::diag!("debug console socket disabled: {e:#}"))
        .ok()
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::io::Write;

    use super::*;
    use crate::bounded_log::LOG_CAP;

    #[test]
    fn a_console_flood_through_the_path_libkrun_opens_stays_within_the_cap() {
        let dir = tempfile::tempdir().unwrap();
        let (sink, drain) = ConsoleSink::start(dir.path()).unwrap();
        // As libkrun opens it: `File::create` on the path it was given.
        let mut guest = File::create(sink.path()).unwrap();
        guest.write_all(b"booting\n").unwrap();
        let line = [b'x'; 4096];
        for _ in 0..1024 {
            guest.write_all(&line).unwrap();
        }
        drop((guest, sink));
        drain.join().unwrap();
        let log = fs::read(dir.path().join(CONSOLE_LOG)).unwrap();
        assert!(log.starts_with(b"booting\n"), "the boot's output is kept");
        let len = u64::try_from(log.len()).unwrap();
        assert!(len <= LOG_CAP, "4 MiB written, {len} kept");
    }
}
