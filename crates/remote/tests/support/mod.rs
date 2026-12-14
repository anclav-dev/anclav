#![allow(dead_code, reason = "each test file uses a part of the support")]
//! A local test "server" (the system's sshd as this user, in a temp folder) and
//! a SOCKS5 proxy in front of it. Nothing of the person's `~/.ssh` is read.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const SSHD: &str = "/usr/sbin/sshd";

pub fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

pub struct Sshd {
    child: Child,
    pub port: u16,
    log: PathBuf,
}

impl Sshd {
    /// Accepts `authorized` (one public key line) for this user.
    pub fn start(dir: &Path, authorized: &str) -> Self {
        let host_key = dir.join("host_ed25519");
        let made = Command::new("ssh-keygen")
            .args(["-q", "-t", "ed25519", "-N", "", "-C", "", "-f"])
            .arg(&host_key)
            .status()
            .unwrap();
        assert!(made.success());
        std::fs::write(dir.join("authorized_keys"), format!("{authorized}\n")).unwrap();
        let port = free_port();
        let config = dir.join("sshd_config");
        std::fs::write(
            &config,
            format!(
                "Port {port}\nListenAddress 127.0.0.1\nHostKey {}\nAuthorizedKeysFile {}\n\
                 PidFile {}\nStrictModes no\nUsePAM no\nPasswordAuthentication no\n\
                 KbdInteractiveAuthentication no\nPubkeyAuthentication yes\nLogLevel VERBOSE\n",
                host_key.display(),
                dir.join("authorized_keys").display(),
                dir.join("sshd.pid").display(),
            ),
        )
        .unwrap();
        let log = dir.join("sshd.log");
        let child = Command::new(SSHD)
            .args(["-D", "-E"])
            .arg(&log)
            .arg("-f")
            .arg(&config)
            .stdin(Stdio::null())
            .spawn()
            .unwrap();
        let since = Instant::now();
        while TcpStream::connect(("127.0.0.1", port)).is_err() {
            assert!(since.elapsed() < Duration::from_secs(10), "sshd did not start");
            std::thread::sleep(Duration::from_millis(50));
        }
        // That probe was a connection too: counted from here.
        std::thread::sleep(Duration::from_millis(200));
        let sshd = Self { child, port, log };
        sshd.mark();
        sshd
    }

    fn mark(&self) {
        let mut f = std::fs::OpenOptions::new().append(true).open(&self.log).unwrap();
        writeln!(f, "-- test mark --").unwrap();
    }

    /// Connections sshd accepted after it started.
    pub fn connections(&self) -> usize {
        let log = std::fs::read_to_string(&self.log).unwrap_or_default();
        let after = log.split("-- test mark --").last().unwrap_or_default();
        after.matches("Connection from").count()
    }
}

impl Drop for Sshd {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A SOCKS5 proxy without login that connects every request to `to` (the
/// test sshd), whatever name it asks for; it counts what it connected.
pub struct Socks {
    pub port: u16,
    pub upstream: Arc<AtomicUsize>,
    stopped: Arc<AtomicBool>,
    live: Arc<Mutex<Vec<TcpStream>>>,
}

impl Socks {
    pub fn start(to: u16) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let upstream = Arc::new(AtomicUsize::new(0));
        let stopped = Arc::new(AtomicBool::new(false));
        let live: Arc<Mutex<Vec<TcpStream>>> = Arc::default();
        let (count, stop, open) = (upstream.clone(), stopped.clone(), live.clone());
        std::thread::spawn(move || {
            for conn in listener.incoming() {
                if stop.load(Ordering::SeqCst) {
                    return;
                }
                let Ok(conn) = conn else { continue };
                let (count, open) = (count.clone(), open.clone());
                std::thread::spawn(move || {
                    let _ = serve(conn, to, &count, &open);
                });
            }
        });
        Self {
            port,
            upstream,
            stopped,
            live,
        }
    }

    /// Ends every connection through it and refuses new ones.
    pub fn kill(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        for s in self.live.lock().unwrap().drain(..) {
            let _ = s.shutdown(Shutdown::Both);
        }
        // Wakes the accept loop so it sees the stop and drops the listener.
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn serve(mut c: TcpStream, to: u16, count: &AtomicUsize, live: &Mutex<Vec<TcpStream>>) -> io::Result<()> {
    let mut head = [0u8; 2];
    c.read_exact(&mut head)?;
    let mut methods = vec![0u8; usize::from(head[1])];
    c.read_exact(&mut methods)?;
    c.write_all(&[5, 0])?;
    let mut req = [0u8; 4];
    c.read_exact(&mut req)?;
    let skip = match req[3] {
        1 => 4,
        3 => {
            let mut n = [0u8; 1];
            c.read_exact(&mut n)?;
            usize::from(n[0])
        }
        _ => 16,
    };
    let mut rest = vec![0u8; skip + 2];
    c.read_exact(&mut rest)?;
    let up = TcpStream::connect(("127.0.0.1", to))?;
    count.fetch_add(1, Ordering::SeqCst);
    c.write_all(&[5, 0, 0, 1, 127, 0, 0, 1, 0, 0])?;
    live.lock().unwrap().extend([c.try_clone()?, up.try_clone()?]);
    let (mut c2, mut up2) = (c.try_clone()?, up.try_clone()?);
    std::thread::spawn(move || {
        let _ = io::copy(&mut c2, &mut up2);
        let _ = up2.shutdown(Shutdown::Write);
    });
    let mut up = up;
    io::copy(&mut up, &mut c)?;
    c.shutdown(Shutdown::Write)
}

/// `<pipe> proxy <socket>` as the app's command line does it, with the
/// system's `nc`.
pub fn pipe(dir: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join("pipe");
    std::fs::write(&path, "#!/bin/sh\nexec /usr/bin/nc -U \"$2\"\n").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// This user's name, as sshd knows it.
pub fn user() -> String {
    let out = Command::new("id").arg("-un").output().unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}
