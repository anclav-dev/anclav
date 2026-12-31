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
        let keys = dir.join("authorized_keys");
        std::fs::write(&keys, format!("{authorized}\n")).unwrap();
        Self::with_config(dir, &keys, "PasswordAuthentication no\n")
    }

    /// Accepts `authorized` only, kept in the `.ssh/authorized_keys` of a home
    /// of its own (`<dir>/srv`): every command there runs with that `HOME`,
    /// so what it writes in `~/.ssh` stays in the test's folder. `passwords`:
    /// it asks for passwords too (which an sshd not run as root never takes).
    pub fn start_with_home(dir: &Path, authorized: &str, passwords: bool) -> Self {
        let home = dir.join("srv");
        std::fs::create_dir_all(home.join(".ssh")).unwrap();
        let keys = home.join(".ssh/authorized_keys");
        std::fs::write(&keys, format!("{authorized}\n")).unwrap();
        let extra = format!(
            "PasswordAuthentication {}\nMaxAuthTries 30\n\
             ForceCommand HOME={} exec /bin/sh -c \"$SSH_ORIGINAL_COMMAND\"\n",
            if passwords { "yes" } else { "no" },
            home.display(),
        );
        Self::with_config(dir, &keys, &extra)
    }

    fn with_config(dir: &Path, authorized_keys: &Path, extra: &str) -> Self {
        let host_key = dir.join("host_ed25519");
        let made = Command::new("ssh-keygen")
            .args(["-q", "-t", "ed25519", "-N", "", "-C", "", "-f"])
            .arg(&host_key)
            .status()
            .unwrap();
        assert!(made.success());
        let config = dir.join("sshd_config");
        let log = dir.join("sshd.log");
        let mut last_log = String::new();
        for _attempt in 0..8 {
            let _ = std::fs::remove_file(&log);
            let port = free_port();
            std::fs::write(
                &config,
                format!(
                    "Port {port}\nListenAddress 127.0.0.1\nHostKey {}\nAuthorizedKeysFile {}\n\
                     PidFile {}\nStrictModes no\nUsePAM no\n\
                     KbdInteractiveAuthentication no\nPubkeyAuthentication yes\nLogLevel VERBOSE\n{extra}",
                    host_key.display(),
                    authorized_keys.display(),
                    dir.join("sshd.pid").display(),
                ),
            )
            .unwrap();
            let mut child = Command::new(SSHD)
                .args(["-D", "-E"])
                .arg(&log)
                .arg("-f")
                .arg(&config)
                .stdin(Stdio::null())
                .spawn()
                .unwrap();
            let since = Instant::now();
            let mut exited = false;
            loop {
                if let Some(_status) = child.try_wait().unwrap() {
                    exited = true;
                    break;
                }
                if TcpStream::connect(("127.0.0.1", port)).is_ok() {
                    // Verify our sshd is still alive (not another process that took `port`).
                    if child.try_wait().unwrap().is_some() {
                        exited = true;
                    }
                    break;
                }
                if since.elapsed() >= Duration::from_secs(10) {
                    let _ = child.kill();
                    let _ = child.wait();
                    exited = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            if !exited {
                // That probe was a connection too: counted from here.
                std::thread::sleep(Duration::from_millis(200));
                if child.try_wait().unwrap().is_none() {
                    let sshd = Self { child, port, log };
                    sshd.mark();
                    return sshd;
                }
            }
            last_log = std::fs::read_to_string(&log).unwrap_or_default();
        }
        panic!("sshd did not start after retries:\n{last_log}");
    }

    /// What sshd logged after it started.
    pub fn log(&self) -> String {
        let log = std::fs::read_to_string(&self.log).unwrap_or_default();
        log.split("-- test mark --").last().unwrap_or_default().to_owned()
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

/// The kept servers of a test, changed as the person would.
#[derive(Clone, Default)]
pub struct Kept(pub Arc<Mutex<Vec<anclav_domain::Server>>>);

impl anclav_app::ServerStore for Kept {
    fn list(&self) -> Result<Vec<anclav_domain::Server>, anclav_app::AdapterError> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn save(&self, server: &anclav_domain::Server) -> Result<(), anclav_app::AdapterError> {
        let mut all = self.0.lock().unwrap();
        all.retain(|s| s.id != server.id);
        all.push(server.clone());
        Ok(())
    }
    fn update(
        &self,
        id: &anclav_domain::ServerId,
        change: &mut dyn FnMut(&mut anclav_domain::Server),
    ) -> Result<Option<anclav_domain::Server>, anclav_app::AdapterError> {
        let mut all = self.0.lock().unwrap();
        Ok(all.iter_mut().find(|s| &s.id == id).map(|s| {
            change(s);
            s.clone()
        }))
    }
    fn delete(&self, id: &anclav_domain::ServerId) -> Result<(), anclav_app::AdapterError> {
        self.0.lock().unwrap().retain(|s| &s.id != id);
        Ok(())
    }
}

/// A server that sends back what it gets, beside sshd (what the exit reaches).
pub fn echo() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for mut c in listener.incoming().flatten() {
            std::thread::spawn(move || {
                let mut b = [0u8; 4];
                if c.read_exact(&mut b).is_ok() {
                    let _ = c.write_all(&b);
                }
            });
        }
    });
    port
}

/// One round trip through the exit's SOCKS5 socket to the echo server.
pub fn through_exit(socks: &Path, port: u16) -> bool {
    let round = || -> io::Result<bool> {
        let mut c = std::os::unix::net::UnixStream::connect(socks)?;
        c.set_read_timeout(Some(Duration::from_secs(5)))?;
        c.write_all(&[5, 1, 0])?;
        let mut hello = [0u8; 2];
        c.read_exact(&mut hello)?;
        let p = port.to_be_bytes();
        c.write_all(&[5, 1, 0, 1, 127, 0, 0, 1, p[0], p[1]])?;
        let mut reply = [0u8; 10];
        c.read_exact(&mut reply)?;
        if reply[1] != 0 {
            return Ok(false);
        }
        c.write_all(b"ping")?;
        let mut back = [0u8; 4];
        c.read_exact(&mut back)?;
        Ok(&back == b"ping")
    };
    round().unwrap_or(false)
}

pub fn eventually(limit: Duration, mut ok: impl FnMut() -> bool) -> bool {
    let since = Instant::now();
    while since.elapsed() < limit {
        if ok() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    false
}
