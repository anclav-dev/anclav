//! What happened to a profile's machine, as its «Events» list shows it
//! (ADR 0026): a fixed set of kinds the page words, a few short facts (a
//! harness's name, a version, why an exit is down) and at most one detail for
//! «More». Text that reaches an event goes through [`redact`] first, so a
//! password, a key or a token never lands in the profile's file. The list stays
//! small: [`KEPT_EVENTS`] events and [`KEPT_DAYS`] days at most.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::computer_tools::{ToolRun, ToolRunResult};
use crate::event_text::is_secret_name;
pub use crate::event_text::{redact, redacted_shown};
use crate::permission::AllowedBy;

/// Events a profile keeps at most.
pub const KEPT_EVENTS: usize = 1000;
/// Days an event is kept.
pub const KEPT_DAYS: u64 = 30;
const DAY_S: u64 = 24 * 60 * 60;
/// Characters of a detail kept: enough for an error's words, never a log.
const DETAIL_MAX: usize = 2000;
/// Characters of a fact's value kept.
const FACT_MAX: usize = 120;
/// Maximum command arguments recorded for one [`EventKind::ToolRan`] event.
const TOOL_ARGS_MAX: usize = 64;
/// Maximum characters kept for one command argument in [`EventKind::ToolRan`].
const TOOL_ARG_MAX: usize = 200;

/// Fact keys for [`EventKind::ToolRan`] (ADR 0026 / ADR 0038).
pub const TOOL_FACT_TOOL: &str = "tool";
pub const TOOL_FACT_PROJECT: &str = "project";
pub const TOOL_FACT_RESULT: &str = "result";
pub const TOOL_FACT_DURATION_MS: &str = "duration_ms";
pub const TOOL_FACT_ALLOWED_BY: &str = "allowed_by";
pub const TOOL_FACT_ARGS: &str = "args";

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
    /// `tool`, `project`, `result`; optional `duration_ms`, `allowed_by`, `args`
    /// (full bounded redacted arguments in `detail`, one per line).
    ToolRan,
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

    /// Builds an [`EventKind::ToolRan`] event with redacted, bounded facts and
    /// per-line argument detail so [`Self::to_tool_run`] recovers command
    /// arguments without breaking `FACT_MAX` or leaking secrets.
    pub fn tool_ran(record: ToolRunRecord<'_>) -> Self {
        let mut event = Self::new(EventKind::ToolRan)
            .fact(TOOL_FACT_TOOL, record.tool_name)
            .fact(TOOL_FACT_PROJECT, record.project)
            .fact(TOOL_FACT_RESULT, record.result.as_str());
        if let Some(ms) = record.duration_ms {
            event = event.fact(TOOL_FACT_DURATION_MS, ms.to_string());
        }
        if let Some(by) = record.allowed_by {
            event = event.fact(TOOL_FACT_ALLOWED_BY, by.as_str());
        }
        let safe_args = redact_tool_args(record.args);
        if !safe_args.is_empty() {
            event = event.fact(TOOL_FACT_ARGS, safe_args.join(" "));
            let detail = format_tool_args_detail(&safe_args, record.args.len() > TOOL_ARGS_MAX);
            if !detail.is_empty() {
                event.detail = Some(detail);
            }
        }
        event
    }

    /// Projects an [`EventKind::ToolRan`] event into a [`ToolRun`] row for the
    /// computer-tool runs journal. Returns `None` for other event kinds or
    /// incomplete rows.
    pub fn to_tool_run(&self, id: String) -> Option<ToolRun> {
        if self.kind != EventKind::ToolRan {
            return None;
        }
        let tool_name = self.fact_of(TOOL_FACT_TOOL)?.to_owned();
        let project = self.fact_of(TOOL_FACT_PROJECT).unwrap_or_default().to_owned();
        let result = ToolRunResult::parse(self.fact_of(TOOL_FACT_RESULT)?)?;
        let duration_ms = self
            .fact_of(TOOL_FACT_DURATION_MS)
            .and_then(|s| s.parse::<u64>().ok());
        let allowed_by = self.fact_of(TOOL_FACT_ALLOWED_BY).and_then(AllowedBy::parse);
        let args = match self.detail.as_deref() {
            Some(detail) if !detail.is_empty() => detail.split('\n').map(ToOwned::to_owned).collect(),
            _ => self.fact_of(TOOL_FACT_ARGS).map_or_else(Vec::new, |s| {
                s.split_whitespace().map(ToOwned::to_owned).collect()
            }),
        };
        Some(ToolRun {
            id,
            tool_name,
            project,
            args,
            at: self.at,
            duration_ms,
            result,
            allowed_by,
        })
    }
}

/// Structured input for recording a computer-tool run as a [`MachineEvent`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolRunRecord<'a> {
    pub tool_name: &'a str,
    pub project: &'a str,
    pub args: &'a [String],
    pub duration_ms: Option<u64>,
    pub result: ToolRunResult,
    pub allowed_by: Option<AllowedBy>,
}

/// Extracts computer-tool run rows from a profile's ADR 0026 events, newest first.
pub fn tool_runs_from_events(events: &[MachineEvent]) -> Vec<ToolRun> {
    events
        .iter()
        .enumerate()
        .rev()
        .filter_map(|(idx, event)| event.to_tool_run(format!("run-{}-{idx}", event.at)))
        .collect()
}

fn redact_tool_args(args: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(args.len().min(TOOL_ARGS_MAX));
    let mut hide_next = false;
    for arg in args.iter().take(TOOL_ARGS_MAX) {
        let clean: String = arg
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        let trimmed = clean.trim();
        let redacted = if hide_next {
            let scheme = matches!(trimmed.to_ascii_lowercase().as_str(), "bearer" | "basic");
            if scheme {
                clean
            } else {
                hide_next = false;
                String::from("…")
            }
        } else {
            hide_next = is_secret_flag(trimmed) || ends_with_secret_label(trimmed);
            redact(&clean)
        };
        out.push(cut(&redacted, TOOL_ARG_MAX));
    }
    out
}

fn is_secret_flag(arg: &str) -> bool {
    let Some(rest) = arg.strip_prefix("--").or_else(|| arg.strip_prefix('-')) else {
        return false;
    };
    if rest.contains('=') || rest.contains(':') {
        return false;
    }
    is_secret_name(&rest.to_ascii_lowercase())
}

fn ends_with_secret_label(arg: &str) -> bool {
    let lower = arg.to_ascii_lowercase();
    if lower == "bearer" {
        return true;
    }
    if !(lower.ends_with(':') || lower.ends_with('=')) {
        return false;
    }
    let bare = lower.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-');
    is_secret_name(bare)
}

fn format_tool_args_detail(safe_args: &[String], overflow_count: bool) -> String {
    let mut out = String::new();
    let mut chars = 0usize;
    let mut truncated = overflow_count;
    let soft_cap = DETAIL_MAX.saturating_sub(2);
    for (idx, arg) in safe_args.iter().enumerate() {
        let arg_chars = arg.chars().count();
        let sep = usize::from(idx > 0);
        let needs_reserve = overflow_count || idx + 1 < safe_args.len();
        let limit = if needs_reserve { soft_cap } else { DETAIL_MAX };
        if chars + sep + arg_chars > limit {
            truncated = true;
            break;
        }
        if sep > 0 {
            out.push('\n');
        }
        out.push_str(arg);
        chars += sep + arg_chars;
    }
    if truncated {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push('…');
    }
    out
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
