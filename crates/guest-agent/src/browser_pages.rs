//! Pages into the running browser (ADR 0009, 0010): the host's, and those
//! programs in the machine ask for (`x-www-browser`, `xdg-open`), handed to it
//! from inside its namespace, or kept until it takes pages.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use anclav_domain::{BROWSER_DISPLAY, BrowserUrl};
use anclav_guest_protocol::BrowserState;
use anyhow::{Context, Result};

use super::{Browser, HAND_OVER_LIMIT};
use crate::browser_limits::enter_args;
use crate::browser_outcome::failed;
use crate::browser_plan::{BROWSER_BIN, BUS_FILE, OPEN_SOCKET, PROFILE_SUBDIR};
use crate::procfs::children_of;
use crate::system::cmd;
use crate::work::short;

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
        let bus = fs::read_to_string(BUS_FILE).context("the browser's bus")?;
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
        fs::create_dir_all(Path::new(OPEN_SOCKET).parent().context("socket folder")?)?;
        let _ = fs::remove_file(OPEN_SOCKET);
        let listener = UnixListener::bind(OPEN_SOCKET).context("listen for pages to open")?;
        fs::set_permissions(OPEN_SOCKET, fs::Permissions::from_mode(0o666))?;
        std::thread::Builder::new().name("pages".into()).spawn(move || {
            for conn in listener.incoming().flatten() {
                let mut line = String::new();
                let _ = BufReader::new(conn.take(8192)).read_line(&mut line);
                let Ok(url) = BrowserUrl::try_from(line.trim().to_owned()) else {
                    continue;
                };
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
            }
        })?;
        Ok(())
    }
}

/// The page-opener side (`x-www-browser <url>`, run by any program): hands the URL
/// to the agent.
pub fn ask_to_open(url: &str) -> Result<()> {
    let mut s = UnixStream::connect(OPEN_SOCKET).context("reach the machine's browser")?;
    writeln!(s, "{url}")?;
    Ok(())
}
