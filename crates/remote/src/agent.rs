//! A private `ssh-agent` per server whose key is in the Keychain: the key goes
//! to it on `ssh-add -`'s stdin and lives only in its memory, never in a file.
//! It runs as long as the app keeps the server's connection.

use std::io::{self, Write};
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
}

impl Agent {
    pub fn start(socket: &Path, key: &PrivateKey) -> io::Result<Self> {
        remove(socket)?;
        let child = Command::new("ssh-agent")
            .env_clear()
            .arg("-D")
            .arg("-a")
            .arg(socket)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let agent = Self {
            child,
            socket: socket.to_owned(),
        };
        let since = Instant::now();
        while !socket.exists() {
            if since.elapsed() > READY_TIMEOUT {
                return Err(io::Error::other("the key's agent did not start"));
            }
            std::thread::sleep(POLL);
        }
        agent.add(key)?;
        Ok(agent)
    }

    fn add(&self, key: &PrivateKey) -> io::Result<()> {
        let mut add = Command::new("ssh-add")
            .env_clear()
            .env("SSH_AUTH_SOCK", &self.socket)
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
