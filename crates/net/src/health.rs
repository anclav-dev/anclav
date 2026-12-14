//! How a stream exit (the system's, a proxy) stands, for the machine's status: as
//! its last connection found it, or a probe before any.

use crate::exit::ExitError;
use crate::pin::{PinGate, PinMismatch};
use crate::why::{Hop, Why};

/// How the exit stands: the log's English (never raw public IPs), why it does
/// not work when it does not, which hop (`Entry` or `Exit`) failed, and any
/// in-memory pin mismatch details.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExitReport {
    pub text: String,
    pub down: Option<Why>,
    pub hop: Option<Hop>,
    pub pin_mismatch: Option<PinMismatch>,
}

impl ExitReport {
    /// Report emitted for a non-open fail-closed pin gate; never puts raw IPs in `text`.
    pub fn from_pin_gate(gate: &PinGate) -> Option<Self> {
        match gate {
            PinGate::Open => None,
            PinGate::Pending => Some(Self {
                text: "verifying pinned exit".to_owned(),
                down: Some(Why::ExitPinPending),
                hop: Some(Hop::Exit),
                pin_mismatch: None,
            }),
            PinGate::Unverified(why) => Some(Self {
                text: "exit paused".to_owned(),
                down: Some(why.clone()),
                hop: Some(Hop::Exit),
                pin_mismatch: None,
            }),
            PinGate::Mismatch(mismatch) => Some(Self {
                text: "exit paused".to_owned(),
                down: Some(Why::ExitPinMismatch),
                hop: Some(Hop::Exit),
                pin_mismatch: Some(mismatch.clone()),
            }),
        }
    }
}

/// When a probe of the exit (one connection to a proxy, no request) ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Probe {
    /// As the machine started: it speaks only while nothing else has.
    Start,
    /// Asked for by something that needs the exit now (an install): what it
    /// finds is the freshest word.
    Asked,
}

#[derive(Debug, Clone)]
enum State {
    /// A connection went out through it.
    Up,
    /// A probe reached the proxy after it was down: nothing is known of a login.
    Reached,
    Down(Why, String, Option<Hop>),
}

#[derive(Debug, Default)]
pub struct ExitHealth {
    state: Option<State>,
    pin_gate: PinGate,
}

impl ExitHealth {
    /// None before anything was found.
    pub fn report(&self) -> Option<ExitReport> {
        if let Some(report) = ExitReport::from_pin_gate(&self.pin_gate) {
            return Some(report);
        }
        self.state.as_ref().map(|state| match state {
            State::Up => ExitReport {
                text: "exit up".to_owned(),
                down: None,
                hop: None,
                pin_mismatch: None,
            },
            State::Reached => ExitReport {
                text: "exit reached".to_owned(),
                down: None,
                hop: None,
                pin_mismatch: None,
            },
            State::Down(why, text, hop) => {
                let prefix = if *hop == Some(Hop::Entry) { "entry" } else { "exit" };
                ExitReport {
                    text: format!("{prefix} down: {text}"),
                    down: Some(why.clone()),
                    hop: *hop,
                    pin_mismatch: None,
                }
            }
        })
    }

    /// Updates the fail-closed pin gate; while non-open, takes precedence over
    /// probe/connect state. Transitioning back to `Open` before any guest
    /// connection happened emits `exit up` so status sinks clear stale paused state.
    pub fn set_pin_gate(&mut self, gate: PinGate) {
        let was_gated = !self.pin_gate.is_open();
        self.pin_gate = gate;
        if was_gated && self.pin_gate.is_open() && self.state.is_none() {
            self.state = Some(State::Up);
        }
    }

    /// What a probe found. Not reached: the exit is down until a connection
    /// says otherwise. Reached: says nothing of a login, so it only clears a
    /// down that came from not reaching the proxy or entry hop.
    pub fn probed(&mut self, when: Probe, reached: Result<(), ExitError>) {
        if when == Probe::Start && self.state.is_some() {
            return;
        }
        match reached {
            Err(e) => self.state = Some(State::Down(e.why(), e.to_string(), e.hop())),
            Ok(()) => {
                if let Some(State::Down(
                    Why::ProxyUnreachable
                    | Why::ProxyTimedOut
                    | Why::EntryUnreachable
                    | Why::EntryTimedOut
                    | Why::EntryTunnelDown
                    | Why::EntrySshDown
                    | Why::TorBootstrapFailed
                    | Why::TorBootstrapTimedOut
                    | Why::TorTransportMissing,
                    _,
                    _,
                )) = self.state
                {
                    self.state = Some(State::Reached);
                }
            }
        }
    }

    pub fn connected(&mut self) {
        self.state = Some(State::Up);
    }

    /// The exit or entry hop itself failed (not one destination); `text`: the log's English.
    pub fn down(&mut self, why: Why, text: String, hop: Option<Hop>) {
        let hop = hop.or_else(|| why.hop());
        self.state = Some(State::Down(why, text, hop));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn why(h: &ExitHealth) -> Option<Why> {
        h.report().and_then(|r| r.down)
    }

    #[test]
    fn a_failed_probe_at_start_says_down_until_a_connection_works() {
        let mut h = ExitHealth::default();
        assert_eq!(h.report(), None);
        h.probed(Probe::Start, Ok(()));
        assert_eq!(h.report(), None, "reaching a proxy is not a login");
        h.probed(Probe::Start, Err(ExitError::down(Why::ProxyTimedOut)));
        assert_eq!(why(&h), Some(Why::ProxyTimedOut));
        h.connected();
        assert_eq!(h.report().map(|r| r.text), Some("exit up".to_owned()));
        h.probed(Probe::Start, Err(ExitError::down(Why::ProxyTimedOut)));
        assert_eq!(why(&h), None, "a connection knows better");
    }

    #[test]
    fn an_asked_probe_clears_a_stale_down_and_never_a_refused_login() {
        let mut h = ExitHealth::default();
        h.probed(Probe::Start, Err(ExitError::down(Why::ProxyUnreachable)));
        h.probed(Probe::Asked, Ok(()));
        assert_eq!(why(&h), None, "the proxy is back");
        assert_eq!(h.report().map(|r| r.text), Some("exit reached".to_owned()));
        h.probed(Probe::Asked, Err(ExitError::down(Why::ProxyTimedOut)));
        assert_eq!(why(&h), Some(Why::ProxyTimedOut), "gone again: the freshest word");
        h.down(Why::ProxyLoginRefused, "login refused".into(), Some(Hop::Exit));
        h.probed(Probe::Asked, Ok(()));
        assert_eq!(
            why(&h),
            Some(Why::ProxyLoginRefused),
            "reaching it says nothing of a login"
        );
        h.connected();
        h.probed(Probe::Asked, Ok(()));
        assert_eq!(h.report().map(|r| r.text), Some("exit up".to_owned()));
    }

    #[test]
    fn pin_gate_overrides_probe_and_connect_and_hides_raw_ips_from_text() {
        let mut h = ExitHealth::default();
        h.connected();
        let mismatch = PinMismatch {
            mode: crate::pin::PinMode::Ip,
            expected: "203.0.113.7".into(),
            observed: "198.51.100.9".into(),
        };
        h.set_pin_gate(PinGate::Mismatch(mismatch.clone()));
        let report = h.report().unwrap();
        assert_eq!(report.pin_mismatch, Some(mismatch));
        assert_eq!(report.down, Some(Why::ExitPinMismatch));
        assert!(!report.text.contains("203.0.113.7") && !report.text.contains("198.51.100.9"));
        // Neither probe nor connected clears a pin gate.
        h.probed(Probe::Asked, Ok(()));
        h.connected();
        assert_eq!(why(&h), Some(Why::ExitPinMismatch));
        h.set_pin_gate(PinGate::Open);
        assert_eq!(why(&h), None);
        // Clearing a pin gate before any guest connection happened still emits an up report.
        let mut fresh = ExitHealth::default();
        fresh.set_pin_gate(PinGate::Pending);
        assert_eq!(why(&fresh), Some(Why::ExitPinPending));
        fresh.set_pin_gate(PinGate::Open);
        assert_eq!(fresh.report().and_then(|r| r.down), None);
        assert!(fresh.report().is_some());
    }
}
