//! Wire view types for a profile's browser (ADR 0009, 0010, 0013).

use anclav_app::{BrowserStatus, RuntimeStatus};
use anclav_domain::{BrowserFault, Geometry, Profile};
use serde::Serialize;

use crate::error::{Code, CommandError};

/// Whether the profile's browser can open a page right now (`anclav_app::BrowserCap`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BrowserCap {
    Ready,
    NeedsRestart,
    #[default]
    NotInstalled,
    NoLayer,
    OnServer,
}

impl From<anclav_app::BrowserCap> for BrowserCap {
    fn from(cap: anclav_app::BrowserCap) -> Self {
        match cap {
            anclav_app::BrowserCap::Ready => Self::Ready,
            anclav_app::BrowserCap::NeedsRestart => Self::NeedsRestart,
            anclav_app::BrowserCap::NotInstalled => Self::NotInstalled,
            anclav_app::BrowserCap::NoLayer => Self::NoLayer,
            anclav_app::BrowserCap::OnServer => Self::OnServer,
        }
    }
}

/// A profile's browser as its row in the list tells the page (ADR 0009, 0010).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserView {
    /// A program in the machine asked for a page while the browser was closed
    /// (an agent's sign-in): it waits for the person to open the browser.
    #[serde(rename = "browserWaiting", skip_serializing_if = "std::ops::Not::not")]
    pub waiting: bool,
    /// How many pages programs in the machine asked for since it booted: a new
    /// count asks for the person's attention, never their focus.
    #[serde(rename = "browserOpened", skip_serializing_if = "is_zero")]
    pub opened: u32,
    /// The page that waits, for the confirmation the main window asks (ADR 0010).
    #[serde(rename = "browserPage", skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    /// The browser runs in the machine. This and the three below are always
    /// sent, false, null and 0 included: the page takes them from the row as
    /// they are now, never from an older view of the profile.
    #[serde(rename = "browserOpen")]
    pub open: bool,
    /// The machine closed it after nothing used it for this many minutes
    /// (ADR 0033); null when it did not.
    #[serde(rename = "browserClosedIdle")]
    pub closed_idle: Option<u64>,
    /// It ended with an error (or did not start); until it is opened again.
    #[serde(rename = "browserFailed")]
    pub ended_badly: bool,
    /// How many times its open tabs changed: the page asks for them
    /// (`browser_tabs`) when this moves; 0 while it has none to tell.
    #[serde(rename = "browserTabs")]
    pub tabs: u32,
    /// The start of the browser that runs and takes pages: its window connects
    /// to that one's screen.
    #[serde(skip)]
    pub run: Option<u32>,
    /// Why the browser did not start, as its window tells the person.
    #[serde(skip)]
    pub failed: Option<CommandError>,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes the field by reference"
)]
fn is_zero(n: &u32) -> bool {
    *n == 0
}

const SECS_PER_MINUTE: u64 = 60;

/// Rounds `unused` to the nearest minute (at least 1 when non-zero, 0 when zero).
fn idle_minutes(unused: std::time::Duration) -> u64 {
    if unused.is_zero() {
        return 0;
    }
    (unused.as_secs().saturating_add(SECS_PER_MINUTE / 2) / SECS_PER_MINUTE).max(1)
}

fn failed_code(profile: &Profile, why: BrowserFault) -> Code {
    match why {
        BrowserFault::TimedOut => Code::BrowserLate,
        BrowserFault::Failed => Code::BrowserFailed,
        BrowserFault::NotInstalled if profile.is_direct_host() => Code::NoBrowser,
        BrowserFault::NotInstalled if profile.has_browser() => Code::BrowserAfterRestart,
        BrowserFault::NotInstalled => Code::BrowserNotInstalled,
    }
}

impl BrowserView {
    pub fn of(profile: &Profile, status: &RuntimeStatus) -> Self {
        let RuntimeStatus::Running { browser: Some(b), .. } = status else {
            return Self::default();
        };
        Self {
            waiting: matches!(b, BrowserStatus::Wanted { .. }),
            page: match b {
                BrowserStatus::Wanted { url, .. } => Some(url.as_str().to_owned()),
                _ => None,
            },
            opened: b.opened(),
            open: matches!(b, BrowserStatus::Running { .. }),
            closed_idle: match b {
                BrowserStatus::Stopped {
                    closed_unused: Some(unused),
                } => Some(idle_minutes(*unused)),
                _ => None,
            },
            ended_badly: matches!(b, BrowserStatus::Failed { .. }),
            tabs: match b {
                BrowserStatus::Running { tabs, .. } => *tabs,
                _ => 0,
            },
            run: match b {
                BrowserStatus::Running { run, .. } => Some(*run),
                _ => None,
            },
            failed: match b {
                BrowserStatus::Failed { error, why } => {
                    Some(CommandError::new(failed_code(profile, *why)).with("detail", error))
                }
                _ => None,
            },
        }
    }
}

/// The browser's virtual screen limits and initial window geometry (ADR 0013).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ShownWindow {
    /// The virtual monitor size (`screen.width`, `screen.height`).
    pub screen: (u16, u16),
    /// The maximum available screen area (`screen.availWidth`, `screen.availHeight`):
    /// live VNC resizing is strictly clamped to `<= avail` so `outer <= avail <= screen`.
    pub avail: (u16, u16),
    /// The initial browser window geometry: left, top, width, height.
    pub window: (u16, u16, u16, u16),
}

impl From<Geometry> for ShownWindow {
    fn from(g: Geometry) -> Self {
        Self {
            screen: g.screen,
            avail: g.avail,
            window: (g.avail_at.0, g.avail_at.1, g.outer.0, g.outer.1),
        }
    }
}

/// What a browser view's page is told of its profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserState {
    /// The profile's id (lets the `main` window route events to the right embedded pane).
    pub id: String,
    /// The profile's name, for the window's or tab's title.
    pub name: String,
    /// The start of the browser that runs and takes pages, if one does: a new
    /// one has a screen of its own to connect to.
    pub run: Option<u32>,
    /// Why the browser did not start, as the machine last said: a failure from
    /// before the window's request is forgotten as it asks.
    pub failed: Option<CommandError>,
    /// The profile's «Restore the last session»: when off, closing the browser
    /// loses its tabs, so «✕» asks first. Only the page's own request carries
    /// it (read from the profile's browser settings), not the state events.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub restore_session: Option<bool>,
    /// Minutes unused before the machine closed the browser automatically.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed_idle: Option<u64>,
}

/// What the page's view receives besides the screen's bytes (RFB), which come
/// as raw bytes on the same channel, in order with this
/// ([`crate::bridge::send_bytes`]).
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ViewEvent {
    /// The screen went away (the browser closed or the machine stopped).
    Closed,
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::idle_minutes;

    #[test]
    fn idle_close_rounds_to_the_nearest_minute_with_one_minute_floor_when_nonzero() {
        for (dur, expected) in [
            (Duration::ZERO, 0),
            (Duration::from_millis(500), 1),
            (Duration::from_secs(5), 1),
            (Duration::from_secs(20 * 60 - 5), 20),
            (Duration::from_secs(20 * 60 + 1), 20),
            (Duration::from_secs(20 * 60 + 29), 20),
            (Duration::from_secs(20 * 60 + 30), 21),
        ] {
            assert_eq!(idle_minutes(dur), expected, "{dur:?}");
        }
    }

    #[test]
    fn browser_state_serializes_closed_idle_only_when_present() {
        let manual = super::BrowserState {
            id: "work".into(),
            name: "Work".into(),
            run: None,
            failed: None,
            restore_session: None,
            closed_idle: None,
        };
        let manual_json = serde_json::to_value(manual).unwrap();
        assert!(manual_json.get("closedIdle").is_none());

        let idle = super::BrowserState {
            id: "work".into(),
            name: "Work".into(),
            run: None,
            failed: None,
            restore_session: None,
            closed_idle: Some(20),
        };
        let idle_json = serde_json::to_value(idle).unwrap();
        assert_eq!(idle_json["closedIdle"], 20);
    }

    #[test]
    fn browser_fault_not_installed_maps_accurately_for_direct_host_and_micro_vm() {
        use anclav_app::{BrowserStatus, MachinePhase, MachineReach, RuntimeStatus};
        use anclav_domain::{BrowserFault, Component, Location, ServerId, ServerMode};
        use rand::SeedableRng;
        use rand::rngs::StdRng;

        let running_with = |why: BrowserFault, detail: &str| RuntimeStatus::Running {
            phase: MachinePhase::Ready,
            applied_revision: Some(1),
            error: None,
            exit: None,
            identity: None,
            network: None,
            projects: Vec::new(),
            browser: Some(BrowserStatus::Failed {
                error: detail.into(),
                why,
            }),
            install: None,
            outdated: false,
            memory_given_back: 0,
            reach: MachineReach::Local,
            ports: Vec::new(),
            idle: None,
            tool_asks_seq: 0,
            tool_runs_seq: 0,
        };

        // microVM without browser component -> BrowserNotInstalled.
        let mut vm = crate::views::tests::profile("vm");
        let view = super::BrowserView::of(&vm, &running_with(BrowserFault::NotInstalled, "no layer"));
        let err = view.failed.unwrap();
        assert_eq!(err.code, super::Code::BrowserNotInstalled);
        assert_eq!(err.params.get("detail").map(String::as_str), Some("no layer"));

        // microVM with browser enabled -> BrowserAfterRestart.
        vm.components.set(Component::Browser, true);
        let view = super::BrowserView::of(&vm, &running_with(BrowserFault::NotInstalled, "no layer"));
        assert_eq!(view.failed.unwrap().code, super::Code::BrowserAfterRestart);

        // DirectHost VPS -> NoBrowser carrying setup hint in `detail`.
        let mut direct = crate::views::tests::profile("vps");
        direct.location = Location::Server(ServerId::generate(&mut StdRng::seed_from_u64(5)));
        direct.runtime_mode = ServerMode::DirectHost;
        direct.components.set(Component::Browser, true);
        let view = super::BrowserView::of(&direct, &running_with(BrowserFault::NotInstalled, "install hint"));
        let err = view.failed.unwrap();
        assert_eq!(err.code, super::Code::NoBrowser);
        assert_eq!(err.params.get("detail").map(String::as_str), Some("install hint"));
    }
}
