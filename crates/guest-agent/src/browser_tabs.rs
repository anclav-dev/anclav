//! The browser's open tabs to the host (ADR 0009, «Its tabs»): the agent
//! listens on [`TABS_SOCKET`] for its tab list's host (`browser_tab_host`)
//! and tells the host the latest list while the run that sent it takes
//! pages, only when it changed. Nothing is read on a timer: the browser says
//! when its tabs change.

use std::fs;
use std::io::BufReader;
use std::net::Shutdown;
use std::os::unix::fs::{PermissionsExt, chown, lchown};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use anclav_domain::{BrowserTabs, TabsReceiver, TabsSender, TabsUpdate};
use anyhow::{Context, Result};

use super::Browser;
use crate::browser_plan::VIEW_DIR;
use crate::browser_tab_host::{TABS_SOCKET, prepare_files, read_frame, well_formed, with_tab_list};

/// Tells the host the browser's tabs.
pub type TabsReport = Box<dyn Fn(TabsUpdate) + Send + Sync>;

/// What the tab list said and what the host heard.
pub(super) struct Relay {
    report: TabsReport,
    /// The latest list from the browser's tab list, not told yet or told.
    latest: Mutex<Option<BrowserTabs>>,
    /// The list the host heard last in this run.
    told: Mutex<Option<BrowserTabs>>,
    /// Which pictures the host has (one channel for the agent's life).
    sender: Mutex<TabsSender>,
    /// The tab list's connection: a new one ends the one before.
    conn: Mutex<Option<UnixStream>>,
    /// The agent listens for it: without that the browser gets no tab list.
    serving: AtomicBool,
}

impl Relay {
    pub(super) fn new(report: TabsReport) -> Self {
        Self {
            report,
            latest: Mutex::new(None),
            told: Mutex::new(None),
            sender: Mutex::new(TabsSender::default()),
            conn: Mutex::new(None),
            serving: AtomicBool::new(false),
        }
    }
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Browser {
    /// Listens for the tab list's host: in the screen's folder, the user's.
    pub(super) fn serve_tabs(self: &Arc<Self>) -> Result<()> {
        if self.tabs.is_none() {
            return Ok(());
        }
        fs::create_dir_all(VIEW_DIR)?;
        chown(VIEW_DIR, Some(self.uid), Some(self.gid))?;
        fs::set_permissions(VIEW_DIR, fs::Permissions::from_mode(0o700))?;
        let _ = fs::remove_file(TABS_SOCKET);
        let listener = UnixListener::bind(TABS_SOCKET).context("listen for the tab list")?;
        // The folder is the user's (and root's) alone; never through a link.
        lchown(TABS_SOCKET, Some(self.uid), Some(self.gid))?;
        let me = Arc::clone(self);
        std::thread::Builder::new().name("tabs".into()).spawn(move || {
            for conn in listener.incoming().flatten() {
                me.follow_tabs(conn);
            }
        })?;
        if let Some(relay) = &self.tabs {
            relay.serving.store(true, Ordering::Release);
        }
        Ok(())
    }

    /// Reads the tab list's messages on a thread of its own; a connection
    /// before it is ended (one tab list at a time).
    fn follow_tabs(self: &Arc<Self>, conn: UnixStream) {
        let Some(relay) = &self.tabs else { return };
        let Ok(kept) = conn.try_clone() else { return };
        if let Some(old) = locked(&relay.conn).replace(kept) {
            let _ = old.shutdown(Shutdown::Both);
        }
        let me = Arc::clone(self);
        let reading = std::thread::Builder::new()
            .name("tab-list".into())
            .spawn(move || {
                let mut reader = BufReader::new(conn);
                // This connection's pictures.
                let mut pictures = TabsReceiver::default();
                while let Ok(Some(bytes)) = read_frame(&mut reader) {
                    // One that does not read (any program may connect) is left out.
                    if let Ok(update) = serde_json::from_slice::<TabsUpdate>(&well_formed(&bytes)) {
                        me.tabs_arrived(pictures.take(update));
                    }
                }
            });
        if let Err(e) = reading {
            eprintln!("guest-agent: follow the tab list: {e:#}");
        }
    }

    fn tabs_arrived(&self, tabs: BrowserTabs) {
        let Some(relay) = &self.tabs else { return };
        *locked(&relay.latest) = Some(tabs);
        self.tell_tabs();
    }

    /// Tells the host the latest list once the run takes pages, if it changed.
    /// Under the run's lock, so a list never follows the report of the run's
    /// end.
    pub(super) fn tell_tabs(&self) {
        let Some(relay) = &self.tabs else { return };
        let run = self.run();
        if !run.as_ref().is_some_and(|r| r.ready && !r.stopping) {
            return;
        }
        let Some(latest) = locked(&relay.latest).clone() else {
            return;
        };
        let mut told = locked(&relay.told);
        if told.as_ref() != Some(&latest) {
            (relay.report)(locked(&relay.sender).update(&latest));
            *told = Some(latest);
        }
        drop(run);
    }

    /// The browser's configuration, with the tab list when the host takes it
    /// and its files are in place; whether it is. The tab list is optional:
    /// what fails here only leaves this run without it.
    pub(super) fn with_tabs(&self, config: String) -> (String, bool) {
        if !self
            .tabs
            .as_ref()
            .is_some_and(|r| r.serving.load(Ordering::Acquire))
        {
            return (config, false);
        }
        if let Err(e) = prepare_files(&self.home, self.uid, self.gid) {
            eprintln!("guest-agent: the tab list stays off this run: {e:#}");
            return (config, false);
        }
        (with_tab_list(&config, &self.home.to_string_lossy()), true)
    }

    /// A run starts or ended: what an earlier one said is not its.
    pub(super) fn forget_tabs(&self) {
        if let Some(relay) = &self.tabs {
            *locked(&relay.latest) = None;
            *locked(&relay.told) = None;
        }
    }
}
