//! Pages into the running browser (ADR 0009, 0010): the host's, and those
//! programs in the machine ask for (`x-www-browser`, `xdg-open`), handed to it
//! from inside its namespace, or kept until it takes pages.

use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use anclav_domain::{BROWSER_DISPLAY, BrowserUrl};
use anclav_guest_protocol::BrowserState;
use anyhow::{Context, Result};

use super::{Browser, HAND_OVER_LIMIT};
use crate::browser_limits::enter_args;
use crate::browser_outcome::failed;
use crate::browser_plan::{BROWSER_BIN, BUS_FILE, OPEN_SOCKET, PROFILE_SUBDIR};
use crate::browser_view;
use crate::procfs::children_of;
use crate::system::cmd;
use crate::work::short;

/// Maximum bytes read from [`BUS_FILE`].
const BUS_FILE_MAX: u64 = 4096;
/// Total deadline for a local client on [`OPEN_SOCKET`] to send a URL line.
const REQUEST_READ_TIMEOUT: Duration = Duration::from_secs(2);
/// Minimum socket timeout so sub-millisecond truncation never becomes `0`
/// (infinite wait).
const MIN_SOCKET_TIMEOUT: Duration = Duration::from_millis(1);

impl Browser {
    /// Shows `url` in the running browser, or keeps it until the browser takes
    /// pages; false when it is not running (or closing).
    pub(super) fn page(self: &Arc<Self>, url: String) -> Result<bool> {
        let mut run = self.run();
        match run.as_mut() {
            // One that is closing takes no page: it waits for the next start.
            None => Ok(false),
            Some(r) if r.stopping => Ok(false),
            Some(r) if !r.ready => {
                r.waiting.push(url);
                Ok(true)
            }
            Some(r) => self.show(r.pid, r.started.limited, url).map(|()| true),
        }
    }

    /// Whether browser run `pid` is still active and its process group is alive.
    fn run_still_alive(&self, pid: u32) -> bool {
        let tracked = self.run().as_ref().is_some_and(|r| r.pid == pid && !r.stopping);
        if !tracked {
            return false;
        }
        #[cfg(target_os = "linux")]
        {
            Path::new(&format!("/proc/{pid}")).exists()
        }
        #[cfg(not(target_os = "linux"))]
        {
            true
        }
    }

    fn is_stopping(&self, pid: u32) -> bool {
        self.run().as_ref().is_some_and(|r| r.pid == pid && r.stopping)
    }

    /// Opens `url` in the running browser, from inside its namespace, on a thread:
    /// the agent's channel never waits for it.
    pub(super) fn show(self: &Arc<Self>, pid: u32, limited: bool, url: String) -> Result<()> {
        let me = Arc::clone(self);
        std::thread::Builder::new().name("page".into()).spawn(move || {
            if let Err(e) = me.hand_over(pid, limited, &url) {
                if me.run_still_alive(pid) || me.is_stopping(pid) {
                    eprintln!(
                        "guest-agent: open a page: non-terminal failure while browser pid {pid} is running: {}",
                        short(&e)
                    );
                } else {
                    eprintln!("guest-agent: open a page: failed: {}", short(&e));
                    (me.report)(failed(&e));
                }
            }
        })?;
        Ok(())
    }

    /// A second start of the browser, which passes the page to the running one
    /// over its session bus and ends, from inside its namespaces: under agent
    /// control its PID namespace too, entered through that namespace's first
    /// process (`unshare` forked it from `pid`). What fails says so in fixed
    /// words first: the command line below them holds the page.
    fn hand_over(&self, pid: u32, limited: bool, url: &str) -> Result<()> {
        let target = if limited {
            let first = children_of(Path::new("/proc"), pid);
            *first.first().context("the browser's namespace")?
        } else {
            pid
        };
        let profile = self.home.join(PROFILE_SUBDIR);
        let bus = read_bus_file(Path::new(BUS_FILE)).context("the browser's bus")?;
        let mut args = vec![HAND_OVER_LIMIT.to_owned()];
        args.extend(enter_args(target, limited));
        args.extend([
            "setpriv".to_owned(),
            format!("--reuid={}", self.user),
            format!("--regid={}", self.user),
            "--init-groups".to_owned(),
            "--reset-env".to_owned(),
            "env".to_owned(),
            format!("HOME={}", self.home.display()),
            format!("DBUS_SESSION_BUS_ADDRESS={}", bus.trim()),
            format!("DISPLAY={BROWSER_DISPLAY}"),
            BROWSER_BIN.to_owned(),
            "--profile".to_owned(),
            profile.to_string_lossy().into_owned(),
            url.to_owned(),
        ]);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        cmd("timeout", &args).map(drop).context("hand the page over")
    }

    /// Pages programs in the machine ask for, one URL per connection.
    pub(super) fn serve_requests(self: Arc<Self>) -> Result<()> {
        let dir = Path::new(OPEN_SOCKET).parent().context("socket folder")?;
        fs::create_dir_all(dir)?;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o711))?;
        let _ = fs::remove_file(OPEN_SOCKET);
        let listener = UnixListener::bind(OPEN_SOCKET).context("listen for pages to open")?;
        fs::set_permissions(OPEN_SOCKET, fs::Permissions::from_mode(0o666))?;
        std::thread::Builder::new().name("pages".into()).spawn(move || {
            serve_listener(&listener, REQUEST_READ_TIMEOUT, |url| {
                // Counted either way: each one asks the person's attention,
                // whether the browser was running or not (ADR 0010).
                let opened = self.opened.fetch_add(1, Ordering::Relaxed) + 1;
                let ready = self.run().as_ref().filter(|r| r.ready).map(|r| r.id);
                match self.page(url.as_str().to_owned()) {
                    // A browser still starting says it runs once it takes pages.
                    Ok(true) => {
                        if let Some(run) = ready {
                            self.report_running(run);
                        }
                    }
                    Ok(false) => (self.report)(BrowserState::Wanted { url, opened }),
                    Err(e) => eprintln!("guest-agent: open a page: {e:#}"),
                }
                true
            });
        })?;
        Ok(())
    }
}

/// Total-deadline `Read` adapter over a [`UnixStream`].
///
/// Prevents trickle-slowloris stalls where a local client sends 1 byte per
/// `SO_RCVTIMEO` interval: before each `read()`, the receive timeout is
/// tightened to the remaining time until `deadline`.
struct DeadlineReader<'a> {
    stream: &'a mut UnixStream,
    deadline: Instant,
}

impl<'a> DeadlineReader<'a> {
    fn new(stream: &'a mut UnixStream, timeout: Duration) -> Self {
        Self {
            stream,
            deadline: Instant::now() + timeout,
        }
    }
}

impl Read for DeadlineReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let Some(remaining) = self.deadline.checked_duration_since(Instant::now()) else {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "request read deadline exceeded",
            ));
        };
        if remaining < MIN_SOCKET_TIMEOUT {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "request read deadline exceeded",
            ));
        }
        self.stream.set_read_timeout(Some(remaining))?;
        self.stream.read(buf)
    }
}

fn read_bus_file(path: &Path) -> Result<String> {
    browser_view::read_view_path(path, BUS_FILE_MAX)
}

fn read_open_url(mut conn: UnixStream, timeout: Duration) -> Option<BrowserUrl> {
    conn.set_read_timeout(Some(timeout.max(MIN_SOCKET_TIMEOUT))).ok()?;
    let mut line = String::new();
    let reader = DeadlineReader::new(&mut conn, timeout).take(8192);
    BufReader::new(reader).read_line(&mut line).ok()?;
    BrowserUrl::try_from(line.trim().to_owned()).ok()
}

fn serve_listener(listener: &UnixListener, timeout: Duration, mut on_url: impl FnMut(BrowserUrl) -> bool) {
    for conn in listener.incoming().flatten() {
        let Some(url) = read_open_url(conn, timeout) else {
            continue;
        };
        if !on_url(url) {
            break;
        }
    }
}

/// The page-opener side (`x-www-browser <url>`, run by any program): hands the URL
/// to the agent.
pub fn ask_to_open(url: &str) -> Result<()> {
    let mut s = UnixStream::connect(OPEN_SOCKET).context("reach the machine's browser")?;
    writeln!(s, "{url}")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn bus_file_symlink_is_rejected() {
        let view = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let target = outside.path().join("secret");
        fs::write(&target, "secret").unwrap();

        let bus = view.path().join("bus");
        symlink(&target, &bus).unwrap();
        assert!(read_bus_file(&bus).is_err());

        fs::remove_file(&bus).unwrap();
        fs::write(&bus, "unix:path=/tmp/dbus-1\n").unwrap();
        assert_eq!(read_bus_file(&bus).unwrap(), "unix:path=/tmp/dbus-1\n");
    }

    #[test]
    fn stalled_client_times_out_and_next_client_succeeds() {
        assert_eq!(REQUEST_READ_TIMEOUT, Duration::from_secs(2));
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("open");
        let listener = UnixListener::bind(&sock).unwrap();

        // Queue stalled clients before the accept loop starts so they are
        // guaranteed to be accepted ahead of the valid client.
        let stalled_empty = UnixStream::connect(&sock).unwrap();
        let mut stalled_partial = UnixStream::connect(&sock).unwrap();
        stalled_partial.write_all(b"https://partial.example").unwrap();

        let (tx, rx) = mpsc::channel();
        let server = std::thread::spawn(move || {
            serve_listener(&listener, Duration::from_millis(150), |url| {
                let _ = tx.send(url);
                false
            });
        });

        let mut good = UnixStream::connect(&sock).unwrap();
        writeln!(good, "https://example.com").unwrap();

        let received = rx.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(received.as_str(), "https://example.com");
        server.join().unwrap();
        drop((stalled_empty, stalled_partial));
    }

    #[test]
    fn trickle_slowloris_client_hits_total_deadline_and_next_client_succeeds() {
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("open");
        let listener = UnixListener::bind(&sock).unwrap();

        let mut trickler = UnixStream::connect(&sock).unwrap();
        let trickle_thread = std::thread::spawn(move || {
            // Drip 1 byte every 50 ms (~2.3 s total): each write is well within
            // a 200 ms per-read timeout, so only a total deadline cuts it off.
            for &b in b"https://slowloris.example/aaaaaaaaaaaaaaaaaaaa" {
                if trickler.write_all(&[b]).is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        });

        let (tx, rx) = mpsc::channel();
        let server = std::thread::spawn(move || {
            serve_listener(&listener, Duration::from_millis(200), |url| {
                let _ = tx.send(url);
                false
            });
        });

        let mut good = UnixStream::connect(&sock).unwrap();
        writeln!(good, "https://example.com").unwrap();

        let started = Instant::now();
        let received = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(received.as_str(), "https://example.com");
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "trickler should hit the 200 ms total deadline"
        );
        server.join().unwrap();
        trickle_thread.join().unwrap();
    }
}
