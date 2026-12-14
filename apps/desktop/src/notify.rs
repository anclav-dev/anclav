//! Native macOS notifications for unexpected VM crashes and critical exit drops.
//!
//! Uses `/usr/bin/osascript` with `on run argv` so user/profile strings are
//! passed strictly as argv parameters and NEVER interpolated into `AppleScript`
//! source code (zero injection risk, works reliably in unsigned/ad-hoc `.app`
//! bundles without Developer ID provisioning). Non-macOS targets are a no-op.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use anclav_app::{MachinePhase, RuntimeStatus};
use anclav_domain::{EventKind, MachineEvent, Profile};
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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    pub kind: NotifyKind,
    pub title: String,
    pub body: String,
}

/// Rate-limited macOS notification dispatcher (per `(profile_id, kind)`).
#[derive(Debug, Default)]
pub struct Notifier {
    last_sent: Mutex<HashMap<(String, NotifyKind), Instant>>,
}

impl Notifier {
    /// Evaluates newly recorded machine events and posts native notifications
    /// for unexpected local VM crashes and critical exit drops.
    pub fn on_events(&self, profile: &Profile, status: &RuntimeStatus, events: &[MachineEvent]) {
        for alert in detect_alerts(profile, status, events) {
            self.send(profile.id.as_str(), alert);
        }
    }

    fn send(&self, profile_id: &str, alert: Alert) {
        if !self.allow(profile_id, alert.kind, Instant::now()) {
            return;
        }
        let title = sanitize_text(&alert.title, MAX_TITLE_LEN);
        let body = sanitize_text(&alert.body, MAX_BODY_LEN);
        if title.is_empty() || body.is_empty() {
            return;
        }
        dispatch_os_notification(title, body);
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
    let name = sanitize_text(&profile.name, 48);
    let label = if name.is_empty() {
        profile.id.as_str()
    } else {
        name.as_str()
    };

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
            "proxyLoginRefused" | "proxyWantsLogin" | "entryLoginRefused" => {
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
    let Some(bin) = ["/usr/bin/notify-send", "/usr/local/bin/notify-send"]
        .into_iter()
        .find(|p| Path::new(p).is_file())
    else {
        return;
    };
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
mod tests {
    use super::*;

    fn stopped(last: Option<MachinePhase>, idle: bool) -> RuntimeStatus {
        RuntimeStatus::Stopped {
            last,
            applied_revision: Some(1),
            error: None,
            idle,
        }
    }

    #[test]
    fn sanitize_text_strips_controls_secrets_and_ips() {
        let dirty = "Alert\"\n\x07Bearer sk-ant-secret12345678\tfrom 203.0.113.9 /Users/alice";
        let clean = sanitize_text(dirty, 180);
        assert!(!clean.contains('\n') && !clean.contains('\x07') && !clean.contains('\t'));
        assert!(!clean.contains("sk-ant-secret12345678"), "{clean}");
        assert!(!clean.contains("203.0.113.9"), "{clean}");
        assert!(!clean.contains("alice"), "{clean}");
        // Quotes are harmless in argv mode and stay plain characters.
        assert!(clean.contains("Alert\""));
    }

    #[test]
    fn cooldown_rate_limits_per_profile_and_kind() {
        let notifier = Notifier::default();
        let t0 = Instant::now();
        assert!(notifier.allow("work", NotifyKind::VmCrash, t0));
        assert!(!notifier.allow("work", NotifyKind::VmCrash, t0 + Duration::from_secs(10)));
        // Different kind or different profile is still allowed.
        assert!(notifier.allow("work", NotifyKind::ExitDrop, t0 + Duration::from_secs(10)));
        assert!(notifier.allow("other", NotifyKind::VmCrash, t0 + Duration::from_secs(10)));
        // After cooldown expires, allowed again.
        assert!(notifier.allow("work", NotifyKind::VmCrash, t0 + COOLDOWN));
    }

    #[test]
    fn crash_detection_ignores_user_stop_idle_stop_and_orderly_cli_stop() {
        let p = crate::views::tests::profile("work");
        let by_you = vec![MachineEvent::new(EventKind::Stopped).fact("by", "you")];
        assert!(detect_alerts(&p, &stopped(Some(MachinePhase::Stopping), false), &by_you).is_empty());

        let by_idle = vec![MachineEvent::new(EventKind::Stopped).fact("by", "idle")];
        assert!(detect_alerts(&p, &stopped(Some(MachinePhase::Stopping), true), &by_idle).is_empty());

        let cli_stop = vec![MachineEvent::new(EventKind::Stopped).fact("by", "outside")];
        assert!(detect_alerts(&p, &stopped(Some(MachinePhase::Stopping), false), &cli_stop).is_empty());

        // Unexpected crash with error (`by=crash`) notifies.
        let crash = vec![MachineEvent::new(EventKind::Stopped).fact("by", "crash")];
        let alerts = detect_alerts(&p, &stopped(Some(MachinePhase::Failed), false), &crash);
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].kind, NotifyKind::VmCrash);

        // Hard SIGKILL while Ready (`by=outside`, `last=Ready`, `idle=false`) notifies.
        let hard_kill = vec![MachineEvent::new(EventKind::Stopped).fact("by", "outside")];
        let alerts = detect_alerts(&p, &stopped(Some(MachinePhase::Ready), false), &hard_kill);
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].kind, NotifyKind::VmCrash);
    }

    #[test]
    fn exit_drop_notifies_on_pin_mismatch_and_proxy_drop_but_skips_pin_pending() {
        let p = crate::views::tests::profile("work");
        let status = stopped(None, false);

        let pending = vec![MachineEvent::new(EventKind::ExitDown).fact("why", "exitPinPending")];
        assert!(detect_alerts(&p, &status, &pending).is_empty());

        let mismatch = vec![MachineEvent::new(EventKind::ExitDown).fact("why", "exitPinMismatch")];
        let alerts = detect_alerts(&p, &status, &mismatch);
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].kind, NotifyKind::ExitDrop);
        assert!(alerts[0].title.contains("exit blocked"), "{:?}", alerts[0]);

        let down = vec![MachineEvent::new(EventKind::ExitDown).fact("why", "proxyUnreachable")];
        let alerts = detect_alerts(&p, &status, &down);
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].kind, NotifyKind::ExitDrop);
    }
}
