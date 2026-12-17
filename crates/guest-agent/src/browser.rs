//! The profile's browser (ADR 0009): started when the host asks, as the profile's
//! user, in a mount namespace whose root is the shared layer over the machine's;
//! its screen served on a vsock port, pages asked for by programs in the machine
//! (`x-www-browser`, `xdg-open`) opened in it or passed to the host; stopped when
//! the host asks, and nothing of it left running. The host's asks, and the work
//! on its data, run on the browser's lane (`work`), one at a time in the order
//! asked, each within its limit; a start that takes no pages within
//! [`START_LIMIT`] is ended and reported so.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use anclav_guest_protocol::{BrowserCommand, BrowserState};
use anyhow::{Result, bail};

use crate::browser_outcome::failed;
use crate::system::account;
use crate::work::Deadline;
use crate::{browser_profile, browser_screen};

#[path = "browser_guards.rs"]
mod guards;
#[path = "browser_pages.rs"]
mod pages;
#[path = "browser_run.rs"]
mod run;
#[path = "browser_tabs.rs"]
mod tabs;
pub use pages::ask_to_open;
pub use tabs::TabsReport;

/// A page handed to the running browser is there in well under this (seconds).
const HAND_OVER_LIMIT: &str = "15";
/// A started browser takes pages well within this (a few seconds on a cold
/// machine), or it hangs and is ended.
pub const START_LIMIT: Duration = Duration::from_secs(40);
/// The host's asks of the browser (a start up to its spawn, a page, a close)
/// finish within this, waiting behind the one before included.
pub const ASK_LIMIT: Duration = Duration::from_secs(20);
/// A browser asked to quit has saved what it holds and ended within this, or
/// it is ended.
pub const QUIT_LIMIT: Duration = Duration::from_secs(5);

/// Tells the host how the browser stands.
pub type Report = Arc<dyn Fn(BrowserState) + Send + Sync>;

/// The browser while it runs: its process (the namespace's first), which start
/// of the browser it is, whether it takes pages yet (its remote is on its
/// session bus), the pages that wait for that (a page handed over before would
/// start a second browser on the same profile), and whether it was asked to
/// close (it is ending: a start waits for it rather than take it for running).
struct Run {
    pid: u32,
    id: u32,
    fit_pid: Option<u32>,
    ready: bool,
    waiting: Vec<String>,
    stopping: bool,
    /// It took no pages within [`START_LIMIT`] and was ended.
    timed_out: bool,
    /// What its window watcher last said of its screen.
    screen: Screen,
    started: Started,
}

/// A run's screen: with a dialog window open on it (or, limited, with the
/// watcher of its windows ended, so none can be ruled out), an agent's input
/// waits (ADR 0031 § 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    Plain,
    Dialog,
}

impl Screen {
    const fn of(dialog: bool) -> Self {
        if dialog { Self::Dialog } else { Self::Plain }
    }
}

/// What a run started with.
struct Started {
    /// Its device: its check page lays it beside what it shows.
    config: String,
    /// The limits for an agent's control (ADR 0031).
    limited: bool,
}

/// The profile's browser and who runs it.
pub struct Browser {
    user: String,
    uid: u32,
    gid: u32,
    home: PathBuf,
    running: Mutex<Option<Run>>,
    /// Told when a run takes pages and when it ends.
    changed: Condvar,
    /// Starts of the browser since the machine booted.
    runs: AtomicU32,
    /// Pages programs in the machine asked for since it booted.
    opened: AtomicU32,
    report: Report,
    /// Its open tabs to the host, when the host takes them.
    tabs: Option<tabs::Relay>,
}

impl Browser {
    /// Ready to start on request; serves its screen, the page requests and,
    /// when the host takes them (`tabs`), its tab list from now.
    pub fn new(user: &str, report: Report, tabs: Option<TabsReport>) -> Result<Arc<Self>> {
        let (uid, gid, home) = account(user)?;
        if uid == 0 {
            bail!("the browser never runs as root");
        }
        let b = Arc::new(Self {
            user: user.to_owned(),
            uid,
            gid,
            home,
            running: Mutex::new(None),
            changed: Condvar::new(),
            runs: AtomicU32::new(0),
            opened: AtomicU32::new(0),
            report,
            tabs: tabs.map(tabs::Relay::new),
        });
        browser_screen::serve()?;
        Arc::clone(&b).serve_requests()?;
        // Optional: without it the browser runs, only its tabs go untold.
        if let Err(e) = b.serve_tabs() {
            eprintln!("guest-agent: no tab list: {e:#}");
        }
        Ok(b)
    }

    fn run(&self) -> MutexGuard<'_, Option<Run>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The browser takes pages now: the waiting ones go to it, and the host hears
    /// that it runs.
    fn ready(self: &Arc<Self>) {
        let mut run = self.run();
        let Some(r) = run.as_mut() else { return };
        r.ready = true;
        for url in std::mem::take(&mut r.waiting) {
            if let Err(e) = self.show(r.pid, r.started.limited, url) {
                eprintln!("guest-agent: open a page: {e:#}");
            }
        }
        let id = r.id;
        drop(run);
        self.changed.notify_all();
        eprintln!("guest-agent: browser run {id}: takes pages");
        self.report_running(id);
        self.tell_tabs();
    }

    fn report_running(&self, run: u32) {
        let (limited, dialog) = self
            .run()
            .as_ref()
            .filter(|r| r.id == run)
            .map_or((false, false), |r| {
                (r.started.limited, r.screen == Screen::Dialog)
            });
        (self.report)(BrowserState::Running {
            opened: self.opened.load(Ordering::Relaxed),
            run,
            limited,
            dialog,
        });
    }

    /// Whether a dialog window is open on run `id`'s screen, told to the host
    /// once it takes pages. Reported under the run's lock, so it never follows
    /// the report of the run's end.
    fn set_dialog(&self, id: u32, dialog: bool) {
        let mut run = self.run();
        let Some(r) = run.as_mut().filter(|r| r.id == id && !r.stopping) else {
            return;
        };
        if r.screen == Screen::of(dialog) {
            return;
        }
        r.screen = Screen::of(dialog);
        if r.ready {
            (self.report)(BrowserState::Running {
                opened: self.opened.load(Ordering::Relaxed),
                run: id,
                limited: r.started.limited,
                dialog,
            });
        }
    }

    /// Does what the host asked, on the browser's lane; what fails is reported
    /// to the host and returned for the journal.
    pub fn handle(self: &Arc<Self>, command: BrowserCommand, deadline: &Deadline) -> Result<()> {
        let result = match command {
            open @ BrowserCommand::Open { .. } => self.open(open, deadline),
            BrowserCommand::Close => {
                self.close(Duration::ZERO);
                Ok(())
            }
        };
        if let Err(e) = &result {
            (self.report)(failed(e));
        }
        result
    }

    /// Runs `work` as the profile's user (name, home) while the browser is
    /// closed; `None` when it is open. Called on the browser's lane, which
    /// keeps it from starting meanwhile.
    pub fn closed<T>(&self, work: impl FnOnce(&str, &Path) -> T) -> Option<T> {
        if self.run().is_some() {
            return None;
        }
        Some(work(&self.user, &self.home))
    }

    /// Runs strictly read-only `work` with the profile user's identity even
    /// while the browser is open (used for live WAL-safe cookie snapshots).
    pub fn with_profile<T>(&self, work: impl FnOnce(&str, u32, u32, &Path) -> T) -> T {
        work(&self.user, self.uid, self.gid, &self.home)
    }

    /// The browser's profile folder, made as its first start would when it
    /// never ran.
    pub fn profile_folder(&self) -> Result<PathBuf> {
        browser_profile::folder(&self.home, self.uid, self.gid)
    }
}
