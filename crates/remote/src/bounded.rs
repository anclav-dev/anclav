//! A command on a server ends by its deadline. `ConnectTimeout` bounds reaching
//! the server and `ServerAlive*` a dead connection, but neither bounds a command
//! that runs and never ends (a home on a hung NFS server, a wedged user manager):
//! the server's sshd keeps answering. So the local `ssh` is killed at the
//! deadline and the caller gets a [`TooSlow`] instead of waiting forever.
//!
//! Killing the local `ssh` does not stop the command on the server: without a
//! terminal sshd sends it no hangup. So a command runs there under the server's
//! own `timeout` ([`on_server`]), which stops it and its children at the limit
//! even when the connection is gone; the local deadline comes a little later.
//!
//! The input is written and the output read on threads of their own: with a
//! shared connection the master `ssh` holds the pipes too, so a write or a read
//! may outlive the killed client; such a thread is left to end when the master
//! lets go, and the caller is answered at once.

use std::ffi::{OsStr, OsString};
use std::io::{self, Read};
use std::process::{Child, ChildStdin, Output};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use zeroize::Zeroizing;

/// The first wait between looks at a running command; it doubles up to
/// [`POLL_MAX`], so a quick command is seen ending at once and a long one costs
/// a look a few times a second.
const POLL_FIRST: Duration = Duration::from_millis(2);
const POLL_MAX: Duration = Duration::from_millis(100);
/// How long the input's writer is waited for once the command ended.
const WRITER_GRACE: Duration = Duration::from_secs(2);

/// How long the server's `timeout` waits after asking a command to stop before
/// it kills it.
const KILL_AFTER: Duration = Duration::from_secs(5);
/// How long past a command's limit this computer waits for the server to have
/// stopped it: its kill, and the answer's way back.
const SERVER_SLACK: Duration = Duration::from_secs(KILL_AFTER.as_secs() + 2);

/// The command did not finish within its limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooSlow {
    pub limit: Duration,
    /// The server stopped the command; otherwise only this computer stopped
    /// waiting, and the command may still run there.
    pub on_server: bool,
}

impl std::fmt::Display for TooSlow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let secs = self.limit.as_secs_f32();
        if self.on_server {
            write!(
                f,
                "the server did not finish within {secs:.0} s, so the command was stopped there"
            )
        } else {
            write!(
                f,
                "the server did not answer within {secs:.0} s: this computer stopped waiting, and the \
                 command may still be running there"
            )
        }
    }
}

impl std::error::Error for TooSlow {}

/// Writes a command's input, telling the bytes written so far as it goes.
pub type Feed = Box<dyn FnOnce(ChildStdin, &mut dyn FnMut(u64)) -> io::Result<()> + Send>;

/// How long a command may take.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// From the start, and again from each part of the input written: a long
    /// upload is bounded by a stall, not by its size.
    pub each: Duration,
    /// From the end of the input, when the server still has work to do with it
    /// (a checksum of everything sent); none: `each` goes on.
    pub after_input: Option<Duration>,
}

impl Limits {
    pub const fn within(limit: Duration) -> Self {
        Self {
            each: limit,
            after_input: None,
        }
    }
}

/// An upload with no part written for this long has stalled.
const UPLOAD_STALL: Duration = Duration::from_secs(120);
/// The server checks what came (a sha256 of it) within this, plus a second
/// for every [`CHECK_RATE`] bytes.
const CHECK_BASE: Duration = Duration::from_secs(120);
const CHECK_RATE: u64 = 20 * 1024 * 1024;

/// The limits of an upload of `size` bytes: a stall while sending, then the
/// server's check by size.
pub const fn upload_limits(size: u64) -> Limits {
    Limits {
        each: UPLOAD_STALL,
        after_input: Some(CHECK_BASE.saturating_add(Duration::from_secs(size / CHECK_RATE))),
    }
}

enum Fed {
    Sent(u64),
    Done(io::Result<()>),
}

/// Runs `child` (its pipes made by the caller) to its end or past its limits:
/// `feed` writes its stdin on a thread of its own, `sent` hears the progress
/// here, its output is read meanwhile. Past a limit it is killed and the
/// answer is [`TooSlow`]; a failed write is the answer once it ended.
pub fn finish(
    mut child: Child,
    limits: Limits,
    feed: Feed,
    sent: &mut dyn FnMut(u64),
) -> Result<Output, anclav_app::AdapterError> {
    let (tell, heard) = mpsc::channel();
    match child.stdin.take() {
        Some(stdin) => {
            thread::spawn(move || {
                let progress = tell.clone();
                let done = feed(stdin, &mut |n| {
                    let _ = progress.send(Fed::Sent(n));
                });
                let _ = tell.send(Fed::Done(done));
            });
        }
        None => drop(tell),
    }
    let out = drain(child.stdout.take());
    let err = drain(child.stderr.take());
    let mut deadline = Instant::now() + limits.each;
    let mut limit = limits.each;
    let mut written: Option<io::Result<()>> = None;
    let mut poll = POLL_FIRST;
    let status = loop {
        while let Ok(news) = heard.try_recv() {
            match news {
                Fed::Sent(n) => {
                    sent(n);
                    deadline = Instant::now() + limits.each;
                    limit = limits.each;
                }
                Fed::Done(result) => {
                    if let (Ok(()), Some(after)) = (&result, limits.after_input) {
                        deadline = Instant::now() + after;
                        limit = after;
                    }
                    written = Some(result);
                }
            }
        }
        // Killed only while `try_wait` saw it running: its id is still its own.
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(TooSlow {
                limit,
                on_server: false,
            }
            .into());
        }
        thread::sleep(poll.min(deadline.saturating_duration_since(Instant::now())));
        poll = (poll * 2).min(POLL_MAX);
    };
    // It ended, so its session is over and the pipes close: the threads end.
    let stdout = out.recv().unwrap_or_default();
    let stderr = err.recv().unwrap_or_default();
    // A command that ended before reading all its input leaves the writer to
    // fail on its own a moment later. When the child exited non-zero, a
    // `BrokenPipe` on stdin is a consequence of that early exit and must not
    // mask the child's exit status and stderr; local I/O errors and truncated
    // writes into a zero-exit child still fail.
    let give_up = Instant::now() + WRITER_GRACE;
    while written.is_none() {
        match heard.recv_timeout(give_up.saturating_duration_since(Instant::now())) {
            Ok(Fed::Done(result)) => written = Some(result),
            Ok(Fed::Sent(n)) => sent(n),
            Err(_) => break,
        }
    }
    if let Some(Err(e)) = written
        && (status.success() || e.kind() != io::ErrorKind::BrokenPipe)
    {
        return Err(e.into());
    }
    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

/// The line for the server's shell that runs `command` (a line for that shell
/// too) stopped by the server itself at `limit`: under `timeout`, which ends the
/// command's whole process group, where the server has one that takes `-k`
/// (`GNU`, a recent `BusyBox`); plain elsewhere, bounded by this computer only.
pub fn on_server(command: &OsStr, limit: Duration) -> Result<OsString, anclav_domain::NulByteError> {
    let command = anclav_domain::shell_quote_single(&command.to_string_lossy())?;
    let secs = (limit.as_secs() + u64::from(limit.subsec_nanos() > 0)).max(1);
    let kill = KILL_AFTER.as_secs();
    Ok(format!(
        "timeout -k 1 1 true >/dev/null 2>&1 && exec timeout -k {kill} {secs} sh -c {command} \
         || exec sh -c {command}"
    )
    .into())
}

/// Runs `child`, made with [`on_server`] for `limit`, to its end with `input`
/// as its stdin. Past the limit the answer is [`TooSlow`]: told by the server's
/// `timeout` (GNU's 124, uutils' 125 as on Ubuntu 26.04, 137 or 143 by the
/// signal that ended the command: past the limit none of them is the command's
/// own answer), or by this computer's deadline a little later.
pub fn finish_on_server(
    child: Child,
    limit: Duration,
    input: Zeroizing<Vec<u8>>,
) -> Result<Output, anclav_app::AdapterError> {
    let started = Instant::now();
    let out = finish(
        child,
        Limits::within(limit + SERVER_SLACK),
        bytes(input),
        &mut |_| {},
    )
    .map_err(|e| match e.downcast::<TooSlow>() {
        Ok(_) => TooSlow {
            limit,
            on_server: false,
        }
        .into(),
        Err(e) => e,
    })?;
    if started.elapsed() >= limit && matches!(out.status.code(), Some(124 | 125 | 137 | 143)) {
        return Err(TooSlow {
            limit,
            on_server: true,
        }
        .into());
    }
    Ok(out)
}

/// A command's input, given whole. It may carry secrets (a machine's exit
/// secrets, a disk key) and the writer may outlive the call, so the copy is
/// wiped wherever it is dropped: after the write, or with a writer never run.
pub fn bytes(input: Zeroizing<Vec<u8>>) -> Feed {
    Box::new(move |mut stdin, _| io::Write::write_all(&mut stdin, &input))
}

fn drain(pipe: Option<impl Read + Send + 'static>) -> mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut p) = pipe {
            let _ = p.read_to_end(&mut bytes);
        }
        let _ = tx.send(bytes);
    });
    rx
}

#[cfg(test)]
#[path = "bounded_tests.rs"]
mod tests;
