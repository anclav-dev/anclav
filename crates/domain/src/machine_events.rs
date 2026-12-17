//! What happened to a profile's machine, as its «Events» list shows it
//! (ADR 0026): a fixed set of kinds the page words, a few short facts (a
//! harness's name, a version, why an exit is down) and at most one detail for
//! «More». Text that reaches an event goes through [`redact`] first, so a
//! password, a key or a token never lands in the profile's file. The list stays
//! small: [`KEPT_EVENTS`] events and [`KEPT_DAYS`] days at most.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub use crate::event_text::{redact, redacted_shown};

/// Events a profile keeps at most.
pub const KEPT_EVENTS: usize = 1000;
/// Days an event is kept.
pub const KEPT_DAYS: u64 = 30;
const DAY_S: u64 = 24 * 60 * 60;
/// Characters of a detail kept: enough for an error's words, never a log.
const DETAIL_MAX: usize = 2000;
/// Characters of a fact's value kept.
const FACT_MAX: usize = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    /// `by`: `you` or `outside` (the command line).
    Started,
    /// `by`: `you`, `idle`, `outside` or `crash`.
    Stopped,
    Restarted,
    /// The person's start did not come up; the detail says why.
    StartFailed,
    /// The running machine reported a failure (its agent, its network).
    Failed,
    /// The running machine booted from an image older than the current one.
    ImageOlder,
    /// The machine came up on the current image after an older one.
    ImageUpdated,
    /// `exit`: the new kind; `later`: the machine runs on the old one until a restart.
    ExitChanged,
    /// `why`: the network's code.
    ExitDown,
    ExitBack,
    /// `result`: `all`, `some` or `none` of the needed hosts answered.
    ReachChanged,
    BrowserInstalled,
    BrowserRemoved,
    BrowserOpened,
    /// `why`: the browser's fault code.
    BrowserFailed,
    /// `harness`, `version`.
    HarnessInstalled,
    /// `harness`, `version`.
    HarnessUpdated,
    HarnessRemoved,
    HarnessFailed,
    /// `harness`.
    SignedIn,
    SignedOut,
    /// `project`, `count`.
    SyncConflict,
    /// `project`, `count`.
    ReviewWaiting,
    /// Kept as one line with a count ([`MachineEvent::count`]).
    MemoryReturned,
    /// `findings`: how many things the check found.
    PrivacyChecked,
    /// `mode`: `off`, `restricted` or `full`; `later`: applies after a restart.
    HostBuildChanged,
    /// `disk`: `yes` or `no`; `secrets`: `yes` or `no`.
    ProfileExported,
    /// `disk`: `yes` or `no`; `secrets`: `yes` or `no`.
    ProfileImported,
}

impl EventKind {
    /// Quiet kinds: one line with a count, however often they come.
    const fn merges(self) -> bool {
        matches!(self, Self::MemoryReturned)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[must_use]
pub struct MachineEvent {
    /// Seconds since the Unix epoch.
    pub at: u64,
    pub kind: EventKind,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub facts: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// How many times it came in a row (quiet kinds only).
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub count: u32,
}

const fn one() -> u32 {
    1
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes the field by reference"
)]
const fn is_one(n: &u32) -> bool {
    *n == 1
}

impl MachineEvent {
    /// An event of `kind`, its time set when it is kept.
    pub fn new(kind: EventKind) -> Self {
        Self {
            at: 0,
            kind,
            facts: BTreeMap::new(),
            detail: None,
            count: 1,
        }
    }

    pub fn fact(mut self, name: &str, value: impl AsRef<str>) -> Self {
        let value = cut(&redact(value.as_ref()), FACT_MAX);
        self.facts.insert(name.to_owned(), value);
        self
    }

    pub fn detail(mut self, detail: impl AsRef<str>) -> Self {
        let text = cut(redact(detail.as_ref()).trim(), DETAIL_MAX);
        self.detail = (!text.is_empty()).then_some(text);
        self
    }

    pub fn fact_of(&self, name: &str) -> Option<&str> {
        self.facts.get(name).map(String::as_str)
    }
}

fn cut(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

/// Keeps `event`, made at `now`, in a profile's `events` (oldest first): a quiet
/// kind right after one of its own adds to its count; then what is past
/// [`KEPT_DAYS`] or beyond [`KEPT_EVENTS`] goes.
pub fn keep(events: &mut Vec<MachineEvent>, mut event: MachineEvent, now: u64) {
    event.at = now;
    match events.last_mut() {
        Some(last) if event.kind.merges() && last.kind == event.kind => {
            last.count = last.count.saturating_add(event.count);
            last.at = now;
        }
        _ => events.push(event),
    }
    let oldest = now.saturating_sub(KEPT_DAYS * DAY_S);
    events.retain(|e| e.at >= oldest);
    let over = events.len().saturating_sub(KEPT_EVENTS);
    events.drain(..over);
}

#[cfg(test)]
#[path = "machine_events_tests.rs"]
mod tests;
