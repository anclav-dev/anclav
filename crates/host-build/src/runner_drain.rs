//! A run's output, read while it runs and ended by a deadline of its own
//! ([ADR 0030]).
//!
//! The pipes are read without blocking from the thread that waits for the run, so
//! the wait never depends on who else holds their other ends: a process the run
//! left behind (`setsid` and a double fork) that keeps stdout open cannot keep the
//! run, the bridge's turn or a «stop» waiting. When the run has ended and what it
//! started is killed, the output gets a short grace; the processes still holding
//! the pipes are then looked up and killed ([`holders`]), and the pipes are closed
//! with the output marked cut short.
//!
//! [ADR 0030]: ../../docs/adr/0030-host-build-bridge.md

use std::fs::File;
use std::io::{ErrorKind, Read};
use std::os::fd::{AsRawFd, OwnedFd};
use std::process::{ChildStderr, ChildStdout, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::process::{Pid, Signal, getpid, getuid, kill_process};

/// Chunk size used while draining child stdout/stderr pipes.
const READ_CHUNK_BYTES: usize = 8192;
/// Lists open files: which processes hold a pipe.
const LSOF: &str = "/usr/sbin/lsof";
/// When a pipe's holder started.
pub(crate) const PS: &str = "/bin/ps";
/// How long `lsof` or `ps` may take, and how much of what it prints is read.
pub(crate) const TOOL_DEADLINE: Duration = Duration::from_secs(3);
const TOOL_OUTPUT_CAP: u64 = 4 * 1024 * 1024;
/// Most chunks read from one pipe per [`Drain::pump`].
const CHUNKS_PER_PUMP: usize = 64;

/// One captured stream: its pipe while open, what it gave, whether it was cut.
struct Stream {
    pipe: Option<File>,
    out: Vec<u8>,
    truncated: bool,
}

/// A run's stdout and stderr, each capped at `cap` bytes.
pub(crate) struct Drain {
    streams: [Stream; 2],
    cap: usize,
}

impl Drain {
    /// Takes the child's pipes (either may be absent) and stops them blocking.
    pub(crate) fn new(stdout: Option<ChildStdout>, stderr: Option<ChildStderr>, cap: usize) -> Self {
        let stream = |fd: Option<OwnedFd>| Stream {
            pipe: fd
                .filter(|fd| rustix::io::ioctl_fionbio(fd, true).is_ok())
                .map(File::from),
            out: Vec::new(),
            truncated: false,
        };
        Self {
            streams: [
                stream(stdout.map(OwnedFd::from)),
                stream(stderr.map(OwnedFd::from)),
            ],
            cap,
        }
    }

    /// Whether a pipe is still open (someone may still write to it).
    pub(crate) fn open(&self) -> bool {
        self.streams.iter().any(|s| s.pipe.is_some())
    }

    /// Waits up to `wait` for output and reads all there is; with no pipe open, just waits.
    pub(crate) fn pump(&mut self, wait: Duration) {
        if !self.open() {
            thread::sleep(wait);
            return;
        }
        let Ok(timeout) = Timespec::try_from(wait) else {
            return;
        };
        let ready = {
            let mut fds: Vec<PollFd<'_>> = self
                .streams
                .iter()
                .filter_map(|s| s.pipe.as_ref())
                .map(|p| PollFd::new(p, PollFlags::IN))
                .collect();
            // Interrupted or failed: reading finds out what is there.
            poll(&mut fds, Some(&timeout)).map_or(true, |n| n > 0)
        };
        if ready {
            let cap = self.cap;
            for stream in &mut self.streams {
                stream.read_available(cap);
            }
        }
    }

    /// The numbers of the pipes still open, as this process holds them.
    fn open_fds(&self) -> Vec<i32> {
        self.streams
            .iter()
            .filter_map(|s| s.pipe.as_ref().map(AsRawFd::as_raw_fd))
            .collect()
    }

    /// Closes what is still open (that output is cut short) and gives both streams.
    pub(crate) fn finish(self) -> [(Vec<u8>, bool); 2] {
        self.streams.map(|s| (s.out, s.truncated || s.pipe.is_some()))
    }
}

impl Stream {
    /// Reads until the pipe has nothing more for now, or ends.
    fn read_available(&mut self, cap: usize) {
        let Some(pipe) = self.pipe.as_mut() else {
            return;
        };
        let mut buf = [0u8; READ_CHUNK_BYTES];
        // Bounded, so a writer faster than this reader never keeps it from the deadline.
        for _ in 0..CHUNKS_PER_PUMP {
            match pipe.read(&mut buf) {
                Ok(0) => {
                    self.pipe = None;
                    return;
                }
                Ok(n) => {
                    let take = cap.saturating_sub(self.out.len()).min(n);
                    self.out.extend_from_slice(&buf[..take]);
                    self.truncated |= take < n;
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => return,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => {
                    self.pipe = None;
                    return;
                }
            }
        }
    }
}

/// Kills every other process of this user that holds the other end of a pipe
/// `drain` still has open and started within the last `within` (the run's time):
/// whatever the run left behind writing to it, wherever it moved in the process
/// tree, and nothing older.
pub(crate) fn kill_holders(drain: &Drain, within: Duration) {
    let held = holders(&drain.open_fds());
    if held.is_empty() {
        return;
    }
    let list = held.iter().map(i32::to_string).collect::<Vec<_>>().join(",");
    let ages = bounded_output(
        Command::new(PS).args(["-o", "pid=,etime=", "-p", &list]),
        TOOL_DEADLINE,
    );
    for pid in started_within(&ages, within) {
        if held.contains(&pid)
            && let Some(pid) = Pid::from_raw(pid)
        {
            let _ = kill_process(pid, Signal::KILL);
        }
    }
}

/// The processes in `ps -o pid=,etime=` output that started within `within` (a
/// second of slack for the rounding of `etime`).
pub(crate) fn started_within(text: &str, within: Duration) -> Vec<i32> {
    text.lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let pid = words.next()?.parse::<i32>().ok()?;
            let age = elapsed(words.next()?)?;
            (age <= within.as_secs().saturating_add(1)).then_some(pid)
        })
        .collect()
}

/// Seconds of an `etime` value: `[[dd-]hh:]mm:ss`.
fn elapsed(etime: &str) -> Option<u64> {
    let (days, clock) = match etime.split_once('-') {
        Some((d, rest)) => (d.parse::<u64>().ok()?, rest),
        None => (0, etime),
    };
    let mut secs = 0u64;
    for part in clock.split(':') {
        secs = secs.checked_mul(60)?.checked_add(part.parse::<u64>().ok()?)?;
    }
    days.checked_mul(86_400)?.checked_add(secs)
}

/// What `cmd` prints within `wait`, at most [`TOOL_OUTPUT_CAP`] bytes; it is
/// killed when it takes longer (a stale network mount, thousands of files).
pub(crate) fn bounded_output(cmd: &mut Command, wait: Duration) -> String {
    let spawned = cmd
        .env_clear()
        .env("LC_ALL", "C")
        .env("TZ", "UTC")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = spawned else {
        return String::new();
    };
    let reader = child.stdout.take().map(|out| {
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = out.take(TOOL_OUTPUT_CAP).read_to_end(&mut bytes);
            bytes
        })
    });
    let until = Instant::now() + wait;
    loop {
        match child.try_wait() {
            Ok(None) if Instant::now() < until => thread::sleep(Duration::from_millis(10)),
            Ok(Some(_)) => break,
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break;
            }
        }
    }
    let bytes = reader.and_then(|r| r.join().ok()).unwrap_or_default();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The processes holding the write ends of this process's pipes `fds`.
fn holders(fds: &[i32]) -> Vec<i32> {
    if fds.is_empty() {
        return Vec::new();
    }
    let me = getpid().as_raw_nonzero().get();
    let list = fds.iter().map(i32::to_string).collect::<Vec<_>>().join(",");
    let mine = lsof(&["-a", "-p", &me.to_string(), "-d", &list]);
    let ends = write_ends(&mine);
    if ends.is_empty() {
        return Vec::new();
    }
    let all = lsof(&["-u", &getuid().as_raw().to_string()]);
    holding(&all, &ends)
        .into_iter()
        .filter(|&pid| pid != me && pid > 1)
        .collect()
}

/// `lsof -F pdn` output for `args`, empty when it could not run in time. `-b`
/// and `-S`: no kernel call that may block (a stale mount) and a timeout of its own.
pub(crate) fn lsof(args: &[&str]) -> String {
    bounded_output(
        Command::new(LSOF)
            .args(["-n", "-P", "-w", "-b", "-S", "2", "-F", "pdn"])
            .args(args),
        TOOL_DEADLINE,
    )
}

/// The other ends (`n->0x…`) of the pipes listed in `text`.
pub(crate) fn write_ends(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| l.strip_prefix("n->0x"))
        .map(|end| format!("0x{end}"))
        .collect()
}

/// The processes in `text` with an open file whose device is one of `ends`.
pub(crate) fn holding(text: &str, ends: &[String]) -> Vec<i32> {
    let mut pid = None;
    let mut out = Vec::new();
    for line in text.lines() {
        if let Some(p) = line.strip_prefix('p') {
            pid = p.parse::<i32>().ok();
        } else if let (Some(dev), Some(p)) = (line.strip_prefix('d'), pid)
            && ends.iter().any(|e| e == dev)
            && !out.contains(&p)
        {
            out.push(p);
        }
    }
    out
}

#[cfg(test)]
#[path = "runner_drain_tests.rs"]
mod tests;
