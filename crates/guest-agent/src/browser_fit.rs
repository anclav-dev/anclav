//! Event-driven X11 display fit enforcer for the profile browser.
//!
//! Runs strictly as the unprivileged profile user (`fit-display` subcommand),
//! connects to `/tmp/.X11-unix/X1` (or the socket it is given), blocks on the
//! X11 Unix socket (0% CPU when idle), and sends EWMH `_NET_WM_STATE_ADD`
//! maximize requests whenever a normal client window is restored or resized
//! away from the root desktop geometry (for example by Firefox `SessionStore`
//! restoring a pre-window-manager size). It also says on its output, one line
//! each time it changes, whether a dialog window (a transient or non-normal
//! client: a file chooser, a print or bookmark dialog) is open: an agent's
//! input is refused while one is (ADR 0031 § 5).
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "invoked by Linux guest-agent main and browser_run")
)]

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};

use crate::browser_fit_conn::{X11Conn, connect_with_retry, is_eof_error};
use crate::browser_fit_proto::{
    ATOM_CLIENT_LIST, ATOM_MAX_HORZ, ATOM_MAX_VERT, ATOM_SUPPORTING_WM_CHECK, ATOM_WINDOW_TYPE,
    ATOM_WINDOW_TYPE_NORMAL, ATOM_WM_STATE, ATOM_WM_TRANSIENT_FOR, Atoms, Event, MASK_PROPERTY_CHANGE,
    MASK_STRUCTURE_NOTIFY, X11_DISPLAY_SOCKET, decode_event, encode_maximize_client_message,
    encode_unmaximize_client_message, is_normal_window, needs_maximize,
};

/// Neutral subcommand argument handled by `guest-agent` as the profile user.
pub const FIT_DISPLAY_ARG: &str = "fit-display";
/// What the watcher prints when a dialog window opens, and when none is left.
pub const DIALOG_LINE: &str = "dialog";
pub const NO_DIALOG_LINE: &str = "no dialog";

/// Told whether a dialog window is open, each time that changes.
pub(crate) type Notice = Box<dyn FnMut(bool) + Send>;

/// The display comes up within the browser's own start limit (`START_LIMIT`
/// of `browser`), or never.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(40);

/// Per-window maximize request rate limits so a misbehaving client can never spin.
const MIN_REQUEST_INTERVAL: Duration = Duration::from_millis(100);
const BACKOFF_INTERVAL: Duration = Duration::from_millis(500);
const FAST_ATTEMPTS: u32 = 4;
const MAX_CONSECUTIVE_ATTEMPTS: u32 = 8;

/// Connects to `:1` (at `socket`, or its usual place when empty) as the
/// unprivileged profile user and keeps normal windows maximized until the
/// display server disconnects.
pub fn serve(socket: &str) -> Result<()> {
    #[cfg(target_os = "linux")]
    if rustix::process::getuid().is_root() || rustix::process::geteuid().is_root() {
        anyhow::bail!("fit-display never runs as root");
    }
    let socket = if socket.is_empty() {
        X11_DISPLAY_SOCKET
    } else {
        socket
    };
    let Some(stream) = connect_with_retry(Path::new(socket), CONNECT_TIMEOUT) else {
        return Ok(());
    };
    run_on_stream(
        stream,
        Box::new(|open| {
            let mut out = io::stdout().lock();
            let _ = writeln!(out, "{}", if open { DIALOG_LINE } else { NO_DIALOG_LINE });
            let _ = out.flush();
        }),
    )
}

pub(crate) fn run_on_stream(stream: UnixStream, notice: Notice) -> Result<()> {
    let mut enforcer = match FitEnforcer::connect(stream, notice) {
        Ok(e) => e,
        Err(e) if is_eof_error(&e) => return Ok(()),
        Err(e) => return Err(e),
    };
    match enforcer.run() {
        Ok(()) => Ok(()),
        Err(e) if is_eof_error(&e) => Ok(()),
        Err(e) => Err(e),
    }
}

#[derive(Debug, Clone, Copy)]
struct WindowBudget {
    last_sent: Instant,
    consecutive: u32,
}

impl WindowBudget {
    fn cooldown(self) -> Duration {
        if self.consecutive >= FAST_ATTEMPTS {
            BACKOFF_INTERVAL
        } else {
            MIN_REQUEST_INTERVAL
        }
    }
}

struct FitEnforcer {
    conn: X11Conn,
    root: u32,
    root_size: (u16, u16),
    atoms: Atoms,
    clients: BTreeSet<u32>,
    budgets: BTreeMap<u32, WindowBudget>,
    rechecks: BTreeMap<u32, Instant>,
    /// Client windows that are not normal ones: dialogs.
    dialogs: BTreeSet<u32>,
    /// What `notice` was last told.
    told: bool,
    notice: Notice,
}

impl FitEnforcer {
    fn connect(stream: UnixStream, notice: Notice) -> Result<Self> {
        let (mut conn, setup) = X11Conn::handshake(stream).context("X11 handshake")?;
        let atoms = Atoms {
            supporting_wm_check: conn.intern_atom(ATOM_SUPPORTING_WM_CHECK)?,
            client_list: conn.intern_atom(ATOM_CLIENT_LIST)?,
            wm_state: conn.intern_atom(ATOM_WM_STATE)?,
            max_horz: conn.intern_atom(ATOM_MAX_HORZ)?,
            max_vert: conn.intern_atom(ATOM_MAX_VERT)?,
            window_type: conn.intern_atom(ATOM_WINDOW_TYPE)?,
            window_type_normal: conn.intern_atom(ATOM_WINDOW_TYPE_NORMAL)?,
        };
        conn.select_events(setup.root, MASK_PROPERTY_CHANGE | MASK_STRUCTURE_NOTIFY)
            .context("select root events")?;
        Ok(Self {
            conn,
            root: setup.root,
            root_size: (setup.width, setup.height),
            atoms,
            clients: BTreeSet::new(),
            budgets: BTreeMap::new(),
            rechecks: BTreeMap::new(),
            dialogs: BTreeSet::new(),
            told: false,
            notice,
        })
    }

    fn run(&mut self) -> Result<()> {
        self.sync_clients(Instant::now())?;
        self.tell();
        loop {
            self.run_due_rechecks(Instant::now())?;
            let timeout = self.next_timeout(Instant::now());
            let Some(packet) = self.conn.next_event(timeout)? else {
                continue;
            };
            self.handle_event(decode_event(&packet), Instant::now())?;
            self.tell();
        }
    }

    /// Says whether a dialog window is open, when that changed.
    fn tell(&mut self) {
        let open = !self.dialogs.is_empty();
        if open != self.told {
            self.told = open;
            (self.notice)(open);
        }
    }

    fn next_timeout(&self, now: Instant) -> Option<Duration> {
        let next = self.rechecks.values().min().copied()?;
        Some(next.saturating_duration_since(now).max(Duration::from_millis(1)))
    }

    fn run_due_rechecks(&mut self, now: Instant) -> Result<()> {
        let due: Vec<u32> = self
            .rechecks
            .iter()
            .filter_map(|(&win, &at)| (at <= now).then_some(win))
            .collect();
        for win in due {
            self.rechecks.remove(&win);
            if self.clients.contains(&win) {
                self.inspect_window(win, now)?;
            }
        }
        Ok(())
    }

    fn handle_event(&mut self, event: Event, now: Instant) -> Result<()> {
        match event {
            Event::PropertyNotify { window, atom, .. } => {
                if window == self.root
                    && (atom == self.atoms.client_list || atom == self.atoms.supporting_wm_check)
                {
                    self.sync_clients(now)?;
                } else if self.clients.contains(&window)
                    && (atom == self.atoms.wm_state
                        || atom == self.atoms.window_type
                        || atom == ATOM_WM_TRANSIENT_FOR)
                {
                    self.inspect_window(window, now)?;
                }
            }
            Event::ConfigureNotify {
                window,
                width,
                height,
                override_redirect,
                ..
            } => {
                if window == self.root {
                    if width > 0 && height > 0 {
                        self.root_size = (width, height);
                        self.budgets.clear();
                        self.inspect_all_clients(now)?;
                        // Re-check once after RandR settles in case Openbox
                        // updates its screen area asynchronously.
                        let settle = now + Duration::from_millis(150);
                        for &win in &self.clients {
                            self.rechecks.entry(win).or_insert(settle);
                        }
                    }
                } else if !override_redirect && self.clients.contains(&window) {
                    self.inspect_window(window, now)?;
                }
            }
            Event::MapNotify {
                window,
                override_redirect,
            }
            | Event::ReparentNotify {
                window,
                override_redirect,
                ..
            } => {
                if !override_redirect && self.clients.contains(&window) {
                    self.inspect_window(window, now)?;
                }
            }
            Event::DestroyNotify { window } => self.forget_window(window),
            Event::Other => {}
        }
        Ok(())
    }

    fn sync_clients(&mut self, now: Instant) -> Result<()> {
        self.refresh_root_size()?;
        let listed = self
            .conn
            .get_u32_property(self.root, self.atoms.client_list)?
            .unwrap_or_default();
        let next: BTreeSet<u32> = listed.into_iter().filter(|&w| w != 0).collect();
        let removed: Vec<u32> = self.clients.difference(&next).copied().collect();
        for win in removed {
            self.forget_window(win);
        }
        let added: Vec<u32> = next.difference(&self.clients).copied().collect();
        for win in added {
            let _ = self
                .conn
                .select_events(win, MASK_STRUCTURE_NOTIFY | MASK_PROPERTY_CHANGE);
            self.clients.insert(win);
        }
        self.inspect_all_clients(now)
    }

    fn inspect_all_clients(&mut self, now: Instant) -> Result<()> {
        let windows: Vec<u32> = self.clients.iter().copied().collect();
        for win in windows {
            self.inspect_window(win, now)?;
        }
        Ok(())
    }

    fn inspect_window(&mut self, window: u32, now: Instant) -> Result<()> {
        let Some(types) = self.conn.get_u32_property(window, self.atoms.window_type)? else {
            self.forget_window(window);
            return Ok(());
        };
        let transient = self
            .conn
            .get_u32_property(window, ATOM_WM_TRANSIENT_FOR)?
            .unwrap_or_default();
        if !is_normal_window(&types, self.atoms.window_type_normal, &transient) {
            self.dialogs.insert(window);
            self.budgets.remove(&window);
            self.rechecks.remove(&window);
            return Ok(());
        }
        self.dialogs.remove(&window);
        self.refresh_root_size()?;
        let Some(state) = self.conn.get_u32_property(window, self.atoms.wm_state)? else {
            self.forget_window(window);
            return Ok(());
        };
        let Some(geom) = self.conn.get_geometry(window)? else {
            self.forget_window(window);
            return Ok(());
        };
        let frame_size = match self.conn.query_tree_parent(window)? {
            Some((_, parent)) if parent != 0 && parent != self.root => {
                self.conn.get_geometry(parent)?.map(|g| (g.width, g.height))
            }
            _ => None,
        };
        if !needs_maximize(
            &state,
            self.atoms.max_horz,
            self.atoms.max_vert,
            (geom.width, geom.height),
            frame_size,
            self.root_size,
        ) {
            self.budgets.remove(&window);
            self.rechecks.remove(&window);
            return Ok(());
        }
        let already_maximized = state.contains(&self.atoms.max_horz) && state.contains(&self.atoms.max_vert);
        self.request_maximize(window, already_maximized, now)
    }

    fn request_maximize(&mut self, window: u32, already_maximized: bool, now: Instant) -> Result<()> {
        if let Some(budget) = self.budgets.get(&window).copied() {
            if budget.consecutive >= MAX_CONSECUTIVE_ATTEMPTS {
                return Ok(());
            }
            let ready_at = budget.last_sent + budget.cooldown();
            if now < ready_at {
                self.rechecks.insert(window, ready_at);
                return Ok(());
            }
        }
        // Openbox ignores `_NET_WM_STATE_ADD` on windows already marked maximized
        // even when Xvnc resized the root screen underneath; cycling REMOVE -> ADD
        // forces Openbox to recompute the window geometry to the new root size.
        if already_maximized {
            let unmax = encode_unmaximize_client_message(
                self.root,
                window,
                self.atoms.wm_state,
                self.atoms.max_horz,
                self.atoms.max_vert,
            );
            self.conn.send_request(&unmax)?;
        }
        let msg = encode_maximize_client_message(
            self.root,
            window,
            self.atoms.wm_state,
            self.atoms.max_horz,
            self.atoms.max_vert,
        );
        self.conn.send_request(&msg)?;
        let consecutive = self
            .budgets
            .get(&window)
            .map_or(1, |b| b.consecutive.saturating_add(1));
        self.budgets.insert(
            window,
            WindowBudget {
                last_sent: now,
                consecutive,
            },
        );
        self.rechecks.remove(&window);
        Ok(())
    }

    fn refresh_root_size(&mut self) -> io::Result<()> {
        if let Some(geom) = self.conn.get_geometry(self.root)?
            && geom.width > 0
            && geom.height > 0
            && (geom.width, geom.height) != self.root_size
        {
            self.root_size = (geom.width, geom.height);
            self.budgets.clear();
        }
        Ok(())
    }

    fn forget_window(&mut self, window: u32) {
        self.clients.remove(&window);
        self.dialogs.remove(&window);
        self.budgets.remove(&window);
        self.rechecks.remove(&window);
    }
}

#[cfg(test)]
#[path = "browser_fit_tests.rs"]
mod tests;
