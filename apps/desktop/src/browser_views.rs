//! Wire view types for a profile's browser (ADR 0009, 0010, 0013).

use anclav_app::{BrowserStatus, RuntimeStatus};
use anclav_domain::{BrowserFault, Geometry};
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

impl BrowserView {
    pub fn of(status: &RuntimeStatus) -> Self {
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
            run: match b {
                BrowserStatus::Running { run, .. } => Some(*run),
                _ => None,
            },
            failed: match b {
                BrowserStatus::Failed { error, why } => Some(
                    CommandError::new(match why {
                        BrowserFault::TimedOut => Code::BrowserLate,
                        BrowserFault::Failed => Code::BrowserFailed,
                        BrowserFault::NotInstalled => Code::BrowserNotInstalled,
                    })
                    .with("detail", error),
                ),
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
}

/// What the page's view receives, in order.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ViewEvent {
    /// Screen bytes (RFB), base64.
    Data { data: String },
    /// The screen went away (the browser closed or the machine stopped).
    Closed,
}
