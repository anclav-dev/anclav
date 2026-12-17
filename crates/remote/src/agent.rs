//! A private `ssh-agent` per server whose key is in the Keychain: the key goes
//! to it on `ssh-add -`'s stdin and lives only in its memory and the app's,
//! never in a file. It runs as long as the app keeps the server's connection.
//! Its socket lives in the short run folder under `/tmp`, whose cleaner
//! (systemd-tmpfiles, macOS's daily clean-up) removes what was not touched for
//! days: the agent is started again with its key before a connection is opened
//! anew, so a connection kept for weeks can still come back.

use std::io::{self, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use anclav_domain::PrivateKey;

/// How long a new agent may take to open its socket.
const READY_TIMEOUT: Duration = Duration::from_secs(3);
const POLL: Duration = Duration::from_millis(20);

#[derive(Debug)]
pub struct Agent {
    child: Child,
    socket: PathBuf,
    key: PrivateKey,
}

impl Agent {
    pub fn start(socket: &Path, key: &PrivateKey) -> io::Result<Self> {
        Ok(Self {
            child: serve(socket, key)?,
            socket: socket.to_owned(),
            key: key.clone(),
        })
    }

    /// The agent serves its socket again: started anew with its key when it
    /// ended or its socket is gone.
    pub fn ensure(&mut self) -> io::Result<()> {
        if self.serves() {
            return Ok(());
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        self.child = serve(&self.socket, &self.key)?;
        Ok(())
    }

    /// The agent runs and its socket takes connections.
    fn serves(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None)) && UnixStream::connect(&self.socket).is_ok()
    }
}

/// An `ssh-agent` on `socket` holding `key`.
fn serve(socket: &Path, key: &PrivateKey) -> io::Result<Child> {
    remove(socket)?;
    let mut child = Command::new(crate::command::host_program("ssh-agent"))
        .env_clear()
        .arg("-D")
        .arg("-a")
        .arg(socket)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let since = Instant::now();
    let ready = loop {
        if socket.exists() {
            break add(socket, key);
        }
        if since.elapsed() > READY_TIMEOUT {
            break Err(io::Error::other("the key's agent did not start"));
        }
        std::thread::sleep(POLL);
    };
    if let Err(e) = ready {
        let _ = child.kill();
        let _ = child.wait();
        let _ = remove(socket);
        return Err(e);
    }
    Ok(child)
}

fn add(socket: &Path, key: &PrivateKey) -> io::Result<()> {
    // The server's private key goes to it: never a program a folder on the
    // caller's `PATH` holds (A-05).
    let mut add = Command::new(crate::command::host_program("ssh-add"))
        .env_clear()
        .env("SSH_AUTH_SOCK", socket)
        .args(["-q", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = add.stdin.take() {
        stdin.write_all(key.0.as_bytes())?;
    }
    let out = add.wait_with_output()?;
    if out.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "ssh-add: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )))
    }
}

impl Drop for Agent {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = remove(&self.socket);
    }
}

pub fn remove(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}
