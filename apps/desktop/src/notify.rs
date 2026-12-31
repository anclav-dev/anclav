//! Native OS notifications for unexpected VM crashes, critical exit drops,
//! 60-second idle grace warnings, low-battery stops, and computer-tool asks.
//!
//! - macOS: `/usr/bin/osascript` with `on run argv` so user/profile strings are
//!   passed strictly as argv parameters and NEVER interpolated into `AppleScript`
//!   source code (zero injection risk, works reliably in unsigned/ad-hoc `.app`
//!   bundles without Developer ID provisioning).
//! - Linux: `notify-send --app-name=anclav -- <title> <body>` (strictly `--`
//!   separated argv, zero shell interpolation, silently ignored if absent).

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use anclav_app::{MachinePhase, RuntimeStatus};
use anclav_domain::{EventKind, MachineEvent, Profile, ToolAskKind};
use anclav_store_fs::diagnostics::sanitize;

/// Minimum interval between repeated notifications of the same kind per profile.
const COOLDOWN: Duration = Duration::from_secs(60);
const MAX_TRACKED_KEYS: usize = 256;
const MAX_TITLE_LEN: usize = 80;
const MAX_BODY_LEN: usize = 180;
/// Transient initial `PinGate` verification code — never a critical drop.
const PIN_PENDING_CODE: &str = "exitPinPending";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NotifyKind {
    VmCrash,
    ExitDrop,
    IdleGrace,
    LowBattery,
    ToolAsk,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    pub kind: NotifyKind,
    pub title: String,
    pub body: String,
}

#[derive(Debug, Default)]
struct SeenAsks {
    order: VecDeque<String>,
    set: HashSet<String>,
}

impl SeenAsks {
    fn mark_once(&mut self, ask_id: &str) -> bool {
        if ask_id.is_empty() || !self.set.insert(ask_id.to_owned()) {
            return false;
        }
        self.order.push_back(ask_id.to_owned());
        while self.order.len() > MAX_TRACKED_KEYS {
            if let Some(oldest) = self.order.pop_front() {
                self.set.remove(&oldest);
            }
        }
        true
    }
}

/// Rate-limited OS notification dispatcher (per `(profile_id, kind)` and per `ask_id`).
#[derive(Debug, Default)]
pub struct Notifier {
    last_sent: Mutex<HashMap<(String, NotifyKind), Instant>>,
    seen_asks: Mutex<SeenAsks>,
}

impl Notifier {
    /// Evaluates newly recorded machine events and posts native notifications
    /// for unexpected local VM crashes and critical exit drops.
    pub fn on_events(&self, profile: &Profile, status: &RuntimeStatus, events: &[MachineEvent]) {
        for alert in detect_alerts(profile, status, events) {
            self.send(profile.id.as_str(), alert);
        }
    }

    /// Posts a native notification when a profile enters the 60-second idle grace countdown.
    pub fn on_idle_grace(&self, profile: &Profile) {
        self.send(profile.id.as_str(), idle_grace_alert(profile));
    }

    /// Posts a native notification when low battery initiates stopping local machines.
    pub fn on_low_battery(&self, percent: u8, count: usize) {
        if count == 0 {
            return;
        }
        self.send("__host__", low_battery_alert(percent, count));
    }

    /// Posts a native notification when an agent asks to enable or run a computer tool.
    /// Deduplicated per `ask_id` so distinct asks notify immediately without a profile cooldown.
    pub fn on_tool_ask(&self, ask_id: &str, profile_name: &str, tool_name: &str, kind: ToolAskKind) {
        if !self.allow_ask(ask_id) {
            return;
        }
        Self::dispatch(tool_ask_alert(profile_name, tool_name, kind));
    }

    fn send(&self, profile_id: &str, alert: Alert) {
        if !self.allow(profile_id, alert.kind, Instant::now()) {
            return;
        }
        Self::dispatch(alert);
    }

    fn dispatch(alert: Alert) {
        let title = sanitize_text(&alert.title, MAX_TITLE_LEN);
        let body = sanitize_text(&alert.body, MAX_BODY_LEN);
        if title.is_empty() || body.is_empty() {
            return;
        }
        dispatch_os_notification(title, body);
    }

    pub(crate) fn allow_ask(&self, ask_id: &str) -> bool {
        self.seen_asks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .mark_once(ask_id)
    }

    pub(crate) fn allow(&self, profile_id: &str, kind: NotifyKind, now: Instant) -> bool {
        let mut map = self.last_sent.lock().unwrap_or_else(PoisonError::into_inner);
        let key = (profile_id.to_owned(), kind);
        if let Some(&prev) = map.get(&key)
            && now.saturating_duration_since(prev) < COOLDOWN
        {
            return false;
        }
        if map.len() >= MAX_TRACKED_KEYS {
            map.retain(|_, &mut t| now.saturating_duration_since(t) < COOLDOWN);
        }
        map.insert(key, now);
        true
    }
}

fn profile_label(profile: &Profile) -> String {
    let name = sanitize_text(&profile.name, 48);
    if name.is_empty() {
        profile.id.as_str().to_owned()
    } else {
        name
    }
}

/// Builds the native alert shown when a machine enters its 60-second idle grace window.
#[must_use]
pub(crate) fn idle_grace_alert(profile: &Profile) -> Alert {
    let label = profile_label(profile);
    Alert {
        kind: NotifyKind::IdleGrace,
        title: format!("anclav: {label} will stop in 1 minute"),
        body: "Open anclav to snooze or keep it awake.".into(),
    }
}

/// Builds the native alert shown when low battery triggers stopping local machines.
#[must_use]
pub(crate) fn low_battery_alert(percent: u8, count: usize) -> Alert {
    let body = if count == 1 {
        format!("Battery at {percent}%. Stopping 1 local machine.")
    } else {
        format!("Battery at {percent}%. Stopping {count} local machines.")
    };
    Alert {
        kind: NotifyKind::LowBattery,
        title: "anclav: Low battery".into(),
        body,
    }
}

/// Builds the native alert shown when an agent asks to enable or run a computer tool.
#[must_use]
pub(crate) fn tool_ask_alert(profile_name: &str, tool_name: &str, kind: ToolAskKind) -> Alert {
    let label = sanitize_text(profile_name, 48);
    let tool = sanitize_text(tool_name, 64);
    let tool = if tool.is_empty() { "a computer tool" } else { &tool };
    let title = if label.is_empty() {
        "anclav".to_owned()
    } else {
        format!("anclav: {label}")
    };
    let body = match kind {
        ToolAskKind::Enable => format!("Agent asks to enable {tool}"),
        ToolAskKind::Run => format!("Agent wants to run {tool}"),
    };
    Alert {
        kind: NotifyKind::ToolAsk,
        title,
        body,
    }
}

/// Extracts high-value failure alerts from newly recorded machine events.
///
/// - Unexpected VM crash: local VM stopped with `by=crash`, or stopped outside
///   the app without passing through `MachinePhase::Stopping` and without `idle`.
/// - Critical exit drop: `EventKind::ExitDown` excluding transient `exitPinPending`.
#[must_use]
pub(crate) fn detect_alerts(
    profile: &Profile,
    status: &RuntimeStatus,
    events: &[MachineEvent],
) -> Vec<Alert> {
    let mut alerts = Vec::new();
    let label = profile_label(profile);
    let label = label.as_str();

    for ev in events {
        match ev.kind {
            EventKind::Stopped if profile.location.is_local() && is_unexpected_crash(ev, status) => {
                alerts.push(Alert {
                    kind: NotifyKind::VmCrash,
                    title: format!("anclav: {label} stopped unexpectedly"),
                    body: "The machine exited unexpectedly. Open anclav to inspect its events and logs."
                        .into(),
                });
            }
            EventKind::ExitDown => {
                let why = ev.facts.get("why").map_or("unknown", String::as_str);
                if why == PIN_PENDING_CODE {
                    continue;
                }
                let (title, body) = exit_drop_message(label, why);
                alerts.push(Alert {
                    kind: NotifyKind::ExitDrop,
                    title,
                    body,
                });
            }
            _ => {}
        }
    }
    alerts
}

fn is_unexpected_crash(ev: &MachineEvent, status: &RuntimeStatus) -> bool {
    let by = ev.facts.get("by").map(String::as_str);
    if by == Some("crash") {
        return true;
    }
    if by != Some("outside") {
        return false;
    }
    // An orderly `anclav stop` sets `MachinePhase::Stopping`; an idle stop sets
    // `idle: true`. Exiting directly from `Ready`/`Booting`/`Failed` is a crash.
    matches!(
        status,
        RuntimeStatus::Stopped {
            last: Some(MachinePhase::Ready | MachinePhase::Booting | MachinePhase::Failed),
            idle: false,
            ..
        }
    )
}

fn exit_drop_message(label: &str, why: &str) -> (String, String) {
    if why == "exitPinMismatch" {
        (
            format!("anclav: {label} exit blocked"),
            "Network traffic paused because the pinned exit location changed.".into(),
        )
    } else {
        let reason = match why {
            "proxyAuthUnsupported" | "proxyLoginRefused" | "proxyWantsLogin" | "entryLoginRefused" => {
                "Proxy authentication failed; traffic is blocked."
            }
            "proxyUnreachable" | "proxyTimedOut" | "entryUnreachable" | "entryTimedOut" => {
                "The configured proxy is unreachable; traffic is blocked."
            }
            "entryTunnelDown" | "entrySshDown" | "endpointUnreachable" | "noAnswer" => {
                "The network tunnel dropped; traffic is blocked."
            }
            "torBootstrapFailed" | "torBootstrapTimedOut" => "Tor connection failed; traffic is blocked.",
            _ => "The network exit dropped; traffic is paused fail-closed.",
        };
        (format!("anclav: {label} exit down"), reason.into())
    }
}

/// Sanitizes notification text: redacts secrets/IPs/usernames, strips control
/// characters, collapses whitespace, and caps length.
#[must_use]
pub(crate) fn sanitize_text(raw: &str, max_chars: usize) -> String {
    let redacted = sanitize(raw);
    let mut out = String::with_capacity(redacted.len().min(max_chars));
    let mut prev_space = true;
    for ch in redacted.chars() {
        let mapped = if ch.is_control() { ' ' } else { ch };
        if mapped.is_whitespace() {
            if !prev_space && out.chars().count() < max_chars {
                out.push(' ');
                prev_space = true;
            }
        } else if out.chars().count() < max_chars {
            out.push(mapped);
            prev_space = false;
        } else {
            break;
        }
    }
    out.trim_end().to_owned()
}

#[cfg(all(target_os = "macos", not(test)))]
fn dispatch_os_notification(title: String, body: String) {
    use std::process::{Command, Stdio};

    if crate::window::test_copy() {
        return;
    }
    let _ = std::thread::Builder::new().name("notify".into()).spawn(move || {
        // Arguments are passed strictly via `argv`, never interpolated into AppleScript source.
        let _ = Command::new("/usr/bin/osascript")
            .args([
                "-e",
                "on run argv",
                "-e",
                "display notification (item 1 of argv) with title (item 2 of argv)",
                "-e",
                "end run",
                "--",
                &body,
                &title,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    });
}

#[cfg(all(target_os = "linux", not(test)))]
fn dispatch_os_notification(title: String, body: String) {
    use std::path::Path;
    use std::process::{Command, Stdio};

    if crate::window::test_copy() {
        return;
    }
    let bin = ["/usr/bin/notify-send", "/usr/local/bin/notify-send"]
        .into_iter()
        .find(|p| Path::new(p).is_file())
        .unwrap_or("notify-send");
    let _ = std::thread::Builder::new().name("notify".into()).spawn(move || {
        let _ = Command::new(bin)
            .args(["--app-name=anclav", "--", &title, &body])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    });
}

#[cfg(any(all(not(target_os = "macos"), not(target_os = "linux")), test))]
fn dispatch_os_notification(_title: String, _body: String) {}

#[cfg(test)]
#[path = "notify_tests.rs"]
mod tests;
