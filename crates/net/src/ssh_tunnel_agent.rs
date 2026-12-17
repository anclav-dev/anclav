//! The tunnel's key, never on a disk (ADR 0035): each start loads it into a private
//! `ssh-agent` of its own from memory (`ssh-add -` on stdin, for 60 s at most), its
//! passphrase through a FIFO the askpass helper reads from (kernel memory, never a
//! file's contents). `ssh` signs its login with the agent, which is stopped as soon
//! as the tunnel is up. From the moment it exists the agent is named in the PID
//! file and watched like `ssh` (`Watchdog`), so a VMM that ends mid-start (killed,
//! or libkrun's exit) never leaves it holding the key.

use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use zeroize::Zeroizing;

use super::SshTunnelError;
use super::ops::{
    PRIVATE_DIR, PRIVATE_FILE, clean_command, read_stderr_summary, socket_path, stderr_file, stop_child,
    write_new_file,
};
use super::watchdog::Watchdog;

/// How long the agent keeps the key: the whole start fits in it.
const KEY_LIFETIME_S: &str = "60";
const AGENT_READY: Duration = Duration::from_secs(3);
const ADD_TIMEOUT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(20);
const PUBLIC_MAX: u64 = 16 * 1024;

fn failed(what: impl std::fmt::Display) -> SshTunnelError {
    SshTunnelError::StartupFailed(what.to_string())
}

/// A private `ssh-agent` holding the tunnel's key; stopped when dropped.
pub(super) struct Agent {
    child: Child,
    socket: PathBuf,
    /// Stops the agent when the VMM is gone before the agent was stopped.
    watchdog: Watchdog,
}

impl Agent {
    /// Starts an agent in `work`, loads `key` into it and writes its public half
    /// (`work/id.pub`, for `ssh -i`). `noted` is told the agent's PID as soon as it
    /// runs, before the key goes in (for the PID file the reapers read).
    pub(super) fn start(
        work: &Path,
        key: &str,
        passphrase: Option<&str>,
        noted: &dyn Fn(u32) -> std::io::Result<()>,
    ) -> Result<Self, SshTunnelError> {
        let socket = socket_path(work, "a")?;
        let _ = fs::remove_file(&socket);
        let mut child = clean_command(OsStr::new("ssh-agent"))
            .arg("-D")
            .arg("-a")
            .arg(&socket)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(SshTunnelError::SpawnFailed)?;
        let marker = format!("-a {}", socket.display());
        let watched = noted(child.id()).and_then(|()| Watchdog::start(child.id(), &marker));
        let watchdog = match watched {
            Ok(w) => w,
            Err(e) => {
                stop_child(&mut child);
                return Err(SshTunnelError::Io(e));
            }
        };
        let mut agent = Self {
            child,
            socket,
            watchdog,
        };
        let since = Instant::now();
        while !agent.socket.exists() {
            if since.elapsed() > AGENT_READY || matches!(agent.child.try_wait(), Ok(Some(_))) {
                return Err(failed("ssh-agent did not start"));
            }
            std::thread::sleep(POLL);
        }
        agent.add(work, key, passphrase)?;
        agent.write_public(&work.join("id.pub"))?;
        Ok(agent)
    }

    pub(super) fn socket(&self) -> &Path {
        &self.socket
    }

    pub(super) fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Closes the watchdog's pipe as the VMM's end would.
    #[cfg(test)]
    pub(super) fn sever_watchdog(&mut self) {
        self.watchdog.sever();
    }

    /// Whether the agent has ended (and is reaped).
    #[cfg(test)]
    pub(super) fn ended(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(Some(_)))
    }

    fn add(&self, work: &Path, key: &str, passphrase: Option<&str>) -> Result<(), SshTunnelError> {
        let errors = work.join("ssh-add.err");
        let mut cmd = clean_command(OsStr::new("ssh-add"));
        cmd.env("SSH_AUTH_SOCK", &self.socket)
            .args(["-q", "-t", KEY_LIFETIME_S, "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::from(stderr_file(&errors)?));
        let askpass = passphrase.map(|p| Askpass::stage(work, p)).transpose()?;
        if let Some(a) = &askpass {
            cmd.env("SSH_ASKPASS", &a.script)
                .env("SSH_ASKPASS_REQUIRE", "force")
                .env("DISPLAY", "none");
        }
        let mut child = cmd.spawn().map_err(SshTunnelError::SpawnFailed)?;
        if let Some(mut stdin) = child.stdin.take() {
            let mut whole = Zeroizing::new(key.to_owned());
            if !whole.ends_with('\n') {
                whole.push('\n');
            }
            // A key ssh-add refuses ends its reading early: its answer says why.
            let _ = stdin.write_all(whole.as_bytes());
        }
        let status = wait(&mut child)?;
        drop(askpass);
        let summary = read_stderr_summary(&errors, status);
        let _ = fs::remove_file(&errors);
        if status.success() {
            Ok(())
        } else {
            Err(failed(format!("ssh-add: {summary}")))
        }
    }

    fn write_public(&self, path: &Path) -> Result<(), SshTunnelError> {
        let mut cmd = clean_command(OsStr::new("ssh-add"));
        cmd.env("SSH_AUTH_SOCK", &self.socket).arg("-L");
        let cap = usize::try_from(PUBLIC_MAX).unwrap_or(usize::MAX);
        let out = anclav_host_program::run_bounded(
            &mut cmd,
            anclav_host_program::RunLimits::new(ADD_TIMEOUT, cap, 0),
        )
        .map_err(|err| match err {
            anclav_host_program::RunError::Spawn(e) => SshTunnelError::SpawnFailed(e),
            anclav_host_program::RunError::Wait(e) => SshTunnelError::Io(e),
            anclav_host_program::RunError::TimedOut => failed("ssh-add did not finish (a wrong passphrase?)"),
        })?;
        let listed = String::from_utf8_lossy(&out.stdout);
        let line = listed
            .lines()
            .next()
            .filter(|l| out.status.success() && !l.is_empty());
        let line = line.ok_or_else(|| failed("ssh-agent holds no key"))?;
        let _ = fs::remove_file(path);
        write_new_file(path, format!("{line}\n").as_bytes(), PRIVATE_FILE)?;
        Ok(())
    }
}

impl Drop for Agent {
    fn drop(&mut self) {
        stop_child(&mut self.child);
        // Stopped already: its watchdog has nothing left to do.
        self.watchdog.sever();
        let _ = fs::remove_file(&self.socket);
    }
}

/// Waits for a short-lived helper, which is stopped when it takes too long.
fn wait(child: &mut Child) -> Result<std::process::ExitStatus, SshTunnelError> {
    let since = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if since.elapsed() > ADD_TIMEOUT {
            stop_child(child);
            return Err(failed("ssh-add did not finish (a wrong passphrase?)"));
        }
        std::thread::sleep(POLL);
    }
}

/// The passphrase for `ssh-add`'s askpass helper: a FIFO in the tunnel's private
/// directory that gives it once, then gives nothing (so a wrong passphrase ends
/// `ssh-add` instead of asking again forever).
struct Askpass {
    fifo: PathBuf,
    script: PathBuf,
    done: Arc<AtomicBool>,
    writer: Option<JoinHandle<()>>,
}

impl Askpass {
    fn stage(work: &Path, passphrase: &str) -> Result<Self, SshTunnelError> {
        let fifo = work.join("p");
        let made = clean_command(OsStr::new("mkfifo"))
            .args(["-m", "600"])
            .arg(&fifo)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(SshTunnelError::SpawnFailed)?;
        if !made.success() {
            return Err(failed("cannot make the passphrase's pipe"));
        }
        let script = work.join("askpass");
        let quoted = anclav_domain::shell_quote_single(super::path_utf8(&fifo)?)
            .map_err(|_| failed("passphrase pipe path contains NUL"))?;
        let body = format!("#!/bin/sh\nexec cat {quoted}\n");
        if let Err(e) = write_new_file(&script, body.as_bytes(), PRIVATE_DIR) {
            let _ = fs::remove_file(&fifo);
            return Err(e.into());
        }
        let done = Arc::new(AtomicBool::new(false));
        let writer = {
            let (fifo, done) = (fifo.clone(), Arc::clone(&done));
            let pass = Zeroizing::new(passphrase.to_owned());
            std::thread::Builder::new()
                .name("ssh-askpass".into())
                .spawn(move || feed(&fifo, &pass, &done))?
        };
        Ok(Self {
            fifo,
            script,
            done,
            writer: Some(writer),
        })
    }
}

/// Gives the passphrase to the first reader of `fifo` and nothing to later ones.
fn feed(fifo: &Path, pass: &str, done: &AtomicBool) {
    let mut first = true;
    loop {
        let Ok(mut pipe) = OpenOptions::new().write(true).open(fifo) else {
            return;
        };
        if done.load(Ordering::SeqCst) {
            return;
        }
        if first {
            let _ = pipe.write_all(pass.as_bytes());
            first = false;
        }
    }
}

impl Drop for Askpass {
    fn drop(&mut self) {
        self.done.store(true, Ordering::SeqCst);
        // A writer waiting for a reader gets one (held until it is gone), sees
        // `done` and ends.
        let reader = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(&self.fifo);
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
        drop(reader);
        let _ = fs::remove_file(&self.script);
        let _ = fs::remove_file(&self.fifo);
    }
}
