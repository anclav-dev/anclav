//! Work the host asks for, off the channel its asks come on. Each kind of work
//! has a lane: a thread of its own that runs its jobs one after another, in the
//! order they were asked. Each job has a deadline set when it was asked (waiting
//! in its lane counts): the job gives up at it, and every program it runs is
//! ended there. So the channel only hands jobs over and answers whatever any of
//! them does, and a job that hangs holds up its own lane for its limit at most.
//!
//! Each job's start, end and failure go to the journal, short and typed: what
//! failed, never what the job carried (keys, cookies, pages, file contents).
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "used by the Linux-only modules")
)]

use std::fmt;
use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use rustix::process::{Pid, Signal, kill_process_group};

/// A job that waited in its lane at least this long says so as it starts.
const WAITED: Duration = Duration::from_millis(100);
/// Maximum bytes captured from each of stdout and stderr by [`output_by`].
const MAX_OUTPUT: u64 = 4 * 1024 * 1024;

/// A job's deadline: `limit` after it was asked for.
#[derive(Debug, Clone, Copy)]
pub struct Deadline {
    at: Instant,
    limit: Duration,
}

impl Deadline {
    pub fn after(limit: Duration) -> Self {
        Self {
            at: Instant::now() + limit,
            limit,
        }
    }

    /// This deadline brought forward to `left` from now, when that is sooner
    /// (a step that must leave time for the ones after it).
    #[must_use]
    pub fn within(&self, left: Duration) -> Self {
        Self {
            at: self.at.min(Instant::now() + left),
            limit: self.limit,
        }
    }

    /// The time left; [`TimedOut`] once it passed.
    pub fn left(&self) -> Result<Duration, TimedOut> {
        let left = self.at.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(TimedOut { limit: self.limit });
        }
        Ok(left)
    }
}

/// A job, or a step of one, did not finish within its limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimedOut {
    pub limit: Duration,
}

impl fmt::Display for TimedOut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "timed out after {} s", self.limit.as_secs_f32())
    }
}

impl std::error::Error for TimedOut {}

/// What a job does, given its deadline.
type Work = Box<dyn FnOnce(&Deadline) -> Result<()> + Send>;

struct Job {
    what: &'static str,
    asked: Instant,
    deadline: Deadline,
    work: Work,
}

/// One kind of work, done one job at a time in the order asked.
#[derive(Debug, Clone)]
pub struct Lane {
    jobs: mpsc::Sender<Job>,
}

impl Lane {
    pub fn new(name: &'static str) -> std::io::Result<Self> {
        let (jobs, queue) = mpsc::channel::<Job>();
        thread::Builder::new().name(name.into()).spawn(move || {
            for job in queue {
                run(job);
            }
        })?;
        Ok(Self { jobs })
    }

    /// Queues `work`, named `what` in the journal, to finish within `limit` from now.
    pub fn push(
        &self,
        what: &'static str,
        limit: Duration,
        work: impl FnOnce(&Deadline) -> Result<()> + Send + 'static,
    ) {
        let job = Job {
            what,
            asked: Instant::now(),
            deadline: Deadline::after(limit),
            work: Box::new(work),
        };
        // The lane's thread runs each job under `catch_unwind`: it ends only with
        // the agent, which takes no asks then.
        if self.jobs.send(job).is_err() {
            eprintln!("guest-agent: {what}: not done, its lane is gone");
        }
    }
}

fn run(job: Job) {
    let Job {
        what,
        asked,
        deadline,
        work,
    } = job;
    let waited = asked.elapsed();
    if waited >= WAITED {
        eprintln!(
            "guest-agent: {what}: started after waiting {:.1} s",
            waited.as_secs_f32()
        );
    } else {
        eprintln!("guest-agent: {what}: started");
    }
    let started = Instant::now();
    let outcome = catch_unwind(AssertUnwindSafe(|| work(&deadline)));
    let took = started.elapsed().as_secs_f32();
    match outcome {
        Ok(Ok(())) => eprintln!("guest-agent: {what}: done in {took:.1} s"),
        Ok(Err(e)) => eprintln!("guest-agent: {what}: failed after {took:.1} s: {}", short(&e)),
        Err(_) => eprintln!("guest-agent: {what}: crashed after {took:.1} s"),
    }
}

/// A failure as the journal gets it: a timeout as such, else the outermost
/// step only. The steps are fixed words; what a step worked on (a command
/// line, a program's output) is in the causes below it, never logged.
pub fn short(e: &anyhow::Error) -> String {
    e.downcast_ref::<TimedOut>()
        .map_or_else(|| e.to_string(), ToString::to_string)
}

/// Runs `cmd` to its end or the deadline, `input` on its standard input, and
/// collects its output. At the deadline its whole process group is killed
/// (SIGKILL ends a stopped process too) and it fails with [`TimedOut`].
pub fn output_by(cmd: &mut Command, input: Option<Vec<u8>>, deadline: &Deadline) -> Result<Output> {
    deadline.left()?;
    let mut child = cmd
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()
        .context("start the program")?;
    let leader = child.id();
    // Each pipe on a thread of its own: a program that stops reading or writing
    // holds up only that thread, which ends when the program is killed.
    let feed = child.stdin.take().zip(input).map(|(mut stdin, bytes)| {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let _ = stdin.write_all(&bytes);
            drop(stdin);
            let _ = tx.send(());
        });
        rx
    });
    let out = drain(child.stdout.take());
    let err = drain(child.stderr.take());
    let status = wait_by(child, deadline)?;
    if let Some(ref feed) = feed
        && let Err(e) = finish_by(feed, deadline)
    {
        kill_group(leader);
        return Err(e);
    }
    let stdout = match finish_by(&out, deadline) {
        Ok(b) => b,
        Err(e) => {
            kill_group(leader);
            return Err(e);
        }
    };
    let stderr = match finish_by(&err, deadline) {
        Ok(b) => b,
        Err(e) => {
            kill_group(leader);
            return Err(e);
        }
    };
    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

fn drain(pipe: Option<impl Read + Send + 'static>) -> mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(p) = pipe {
            let _ = p.take(MAX_OUTPUT).read_to_end(&mut bytes);
        }
        let _ = tx.send(bytes);
    });
    rx
}

fn finish_by<T>(rx: &mpsc::Receiver<T>, deadline: &Deadline) -> Result<T> {
    if let Ok(value) = rx.try_recv() {
        return Ok(value);
    }
    let left = deadline.left()?;
    rx.recv_timeout(left).map_err(|e| match e {
        mpsc::RecvTimeoutError::Timeout => TimedOut {
            limit: deadline.limit,
        }
        .into(),
        mpsc::RecvTimeoutError::Disconnected => anyhow::anyhow!("pipe worker exited"),
    })
}

/// Waits for `child`, the leader of its own process group, until the deadline
/// (on a thread that reaps it: its end is seen at once); then kills the group.
pub fn wait_by(mut child: Child, deadline: &Deadline) -> Result<ExitStatus> {
    let leader = child.id();
    let (ended, end) = mpsc::channel();
    thread::spawn(move || {
        let _ = ended.send(child.wait());
    });
    let left = deadline.left().unwrap_or(Duration::ZERO);
    if let Ok(status) = end.recv_timeout(left) {
        return Ok(status?);
    }
    kill_group(leader);
    // Reaped once killed: SIGKILL ends it at once.
    let _ = end.recv();
    Err(TimedOut {
        limit: deadline.limit,
    }
    .into())
}

/// Runs `cmd` in a process group of its own to its end or the deadline, calling
/// `tick` about every `every` while it runs (a download telling its progress).
/// At the deadline the whole group is killed and it fails with [`TimedOut`]:
/// nothing it started outlives the job that asked for it.
pub fn run_ticking(
    cmd: &mut Command,
    deadline: &Deadline,
    every: Duration,
    mut tick: impl FnMut(),
) -> Result<ExitStatus> {
    deadline.left()?;
    let mut child = cmd.process_group(0).spawn().context("start the program")?;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        let Ok(left) = deadline.left() else {
            // Not reaped yet (`try_wait` saw it running): its id is still its own.
            kill_group(child.id());
            let _ = child.wait();
            return Err(TimedOut {
                limit: deadline.limit,
            }
            .into());
        };
        tick();
        thread::sleep(every.min(left));
    }
}

/// Kills the process group `leader` leads, stopped members too.
pub fn kill_group(leader: u32) {
    if let Some(pid) = i32::try_from(leader).ok().and_then(Pid::from_raw) {
        let _ = kill_process_group(pid, Signal::KILL);
    }
}

#[cfg(test)]
#[path = "work_tests.rs"]
mod tests;
