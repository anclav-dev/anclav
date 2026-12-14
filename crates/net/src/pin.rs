//! Fail-closed exit IP / country pinning: blocks all non-local guest traffic
//! while verification is pending, unverified, or mismatched until a verified
//! observation matches the pin or the person updates/disables it.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::time::Duration;

use crate::locate::{Located, Verified};
use crate::why::Why;

/// Default periodic verification cadence while an exit pin is active.
pub const DEFAULT_PIN_CHECK_INTERVAL: Duration = Duration::from_secs(60);

/// Consecutive transient lookup failures (HTTP 429/5xx, timeout, unreachable)
/// required to flip an already-verified `Open` pin to `Unverified`.
/// `Pending` pins never tolerate failures and remain strictly fail-closed.
pub const TRANSIENT_FAILURE_LIMIT: u8 = 3;

/// Which attribute an exit pin locks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinMode {
    Ip,
    Country,
}

/// Optional fail-closed lock on the observed exit IP or ISO-2 country.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum ExitPin {
    #[default]
    Off,
    /// Pause network if the observed exit IP changes from the pinned value.
    /// `None` locks onto the first verified exit IP(s) observed during this run.
    Ip { expected: Option<IpAddr> },
    /// Pause network if the observed exit ISO-2 country changes from the pinned value.
    /// `None` locks onto the first verified exit country observed during this run.
    Country { expected: Option<String> },
}

/// Reported in memory when the observed exit IP or country disagrees with the active pin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinMismatch {
    pub mode: PinMode,
    pub expected: String,
    pub observed: String,
}

/// Explicit fail-closed gate state enforced on every non-local guest connection.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum PinGate {
    /// Pin is off, or the latest verified lookup satisfied the active pin.
    #[default]
    Open,
    /// Pin is active and awaiting initial or post-update verification.
    Pending,
    /// Pin is active, but exit verification failed (blocked echo, TLS MITM,
    /// timeout, or unresolved country).
    Unverified(Why),
    /// Pin is active and observed exit disagreed with the locked value.
    Mismatch(PinMismatch),
}

impl PinGate {
    pub const fn is_open(&self) -> bool {
        matches!(self, Self::Open)
    }

    /// Reason code logged when refusing guest traffic while gated; `None` when open.
    pub fn block_why(&self) -> Option<Why> {
        match self {
            Self::Open => None,
            Self::Pending => Some(Why::ExitPinPending),
            Self::Unverified(why) => Some(why.clone()),
            Self::Mismatch(_) => Some(Why::ExitPinMismatch),
        }
    }
}

impl ExitPin {
    pub const fn is_active(&self) -> bool {
        !matches!(self, Self::Off)
    }
}

/// Stateful fail-closed guard held by the network stack.
#[derive(Debug, Default)]
pub struct PinGuard {
    pin: ExitPin,
    locked_v4: Option<Ipv4Addr>,
    locked_v6: Option<Ipv6Addr>,
    locked_country: Option<String>,
    gate: PinGate,
    last_verified: Option<Verified>,
    transient_failures: u8,
}

impl PinGuard {
    pub fn new(pin: ExitPin) -> Self {
        let mut guard = Self {
            pin: ExitPin::Off,
            locked_v4: None,
            locked_v6: None,
            locked_country: None,
            gate: PinGate::Open,
            last_verified: None,
            transient_failures: 0,
        };
        guard.reset_locks(&pin);
        guard.gate = if pin.is_active() {
            PinGate::Pending
        } else {
            PinGate::Open
        };
        guard.pin = pin;
        guard
    }

    pub const fn is_active(&self) -> bool {
        self.pin.is_active()
    }

    pub const fn is_paused(&self) -> bool {
        !self.gate.is_open()
    }

    pub fn gate(&self) -> &PinGate {
        &self.gate
    }

    pub fn block_why(&self) -> Option<Why> {
        self.gate.block_why()
    }

    /// Evaluates a verified multi-provider lookup against the active pin.
    pub fn observe_verified(&mut self, verified: Verified) -> &PinGate {
        self.transient_failures = 0;
        self.last_verified = Some(verified);
        self.evaluate_last();
        &self.gate
    }

    /// Hard lookup failure (TLS MITM, proxy refusal, hop down, etc.): while a
    /// pin is active, enter fail-closed `Unverified` state immediately and clear
    /// any cached verification so traffic cannot continue unverified.
    pub fn observe_failed(&mut self, why: Why) -> &PinGate {
        self.transient_failures = 0;
        self.last_verified = None;
        if self.pin.is_active() {
            self.gate = PinGate::Unverified(why);
        }
        &self.gate
    }

    /// Forces fail-closed re-verification while preserving any locked IP or
    /// country (for example after rotating the Tor exit circuit live).
    pub fn require_reverify(&mut self) -> &PinGate {
        self.transient_failures = 0;
        self.last_verified = None;
        if self.pin.is_active() {
            self.gate = PinGate::Pending;
        }
        &self.gate
    }

    /// Transient lookup failure (HTTP 429/5xx, timeout, unreachable):
    /// - While `Pending` (before first verification), stays strictly fail-closed.
    /// - While `Mismatch`, preserves the mismatch alert fail-closed.
    /// - After the pin was already verified `Open`, tolerates up to
    ///   `TRANSIENT_FAILURE_LIMIT - 1` consecutive transient blips without
    ///   tearing down established TCP streams, failing closed to `Unverified`
    ///   once sustained verification loss reaches [`TRANSIENT_FAILURE_LIMIT`].
    pub fn observe_transient_failed(&mut self, why: Why) -> &PinGate {
        if !self.pin.is_active() {
            return &self.gate;
        }
        match self.gate {
            PinGate::Open => {
                self.transient_failures = self.transient_failures.saturating_add(1);
                if self.transient_failures >= TRANSIENT_FAILURE_LIMIT {
                    self.last_verified = None;
                    self.gate = PinGate::Unverified(why);
                }
            }
            PinGate::Mismatch(_) => {}
            PinGate::Pending | PinGate::Unverified(_) => {
                self.last_verified = None;
                self.gate = PinGate::Unverified(why);
            }
        }
        &self.gate
    }

    /// Live-updates the pin without restarting the VM.
    /// Disabling clears the gate and drops cached observations so a later
    /// re-enable always re-verifies fail-closed. Updating to an active pin
    /// accepts the fresh observation only if an explicit expected value matches
    /// it; otherwise stays gated fail-closed (`Pending` or `Mismatch`) until a
    /// fresh lookup completes.
    pub fn set_pin(&mut self, pin: ExitPin) -> &PinGate {
        let was_active = self.pin.is_active();
        self.transient_failures = 0;
        self.reset_locks(&pin);
        self.pin = pin;
        if !self.pin.is_active() {
            self.last_verified = None;
            self.gate = PinGate::Open;
            return &self.gate;
        }
        // Re-enabling from Off never trusts an old cached lookup: gate Pending.
        if !was_active {
            self.last_verified = None;
            self.gate = PinGate::Pending;
            return &self.gate;
        }
        let has_explicit = match &self.pin {
            ExitPin::Off => false,
            ExitPin::Ip { expected } => expected.is_some(),
            ExitPin::Country { expected } => expected.is_some(),
        };
        if has_explicit && self.last_verified.is_some() {
            self.evaluate_last();
        } else {
            self.last_verified = None;
            self.gate = PinGate::Pending;
        }
        &self.gate
    }

    fn reset_locks(&mut self, pin: &ExitPin) {
        self.locked_v4 = None;
        self.locked_v6 = None;
        self.locked_country = None;
        match pin {
            ExitPin::Ip {
                expected: Some(IpAddr::V4(v4)),
            } => self.locked_v4 = Some(*v4),
            ExitPin::Ip {
                expected: Some(IpAddr::V6(v6)),
            } => self.locked_v6 = Some(*v6),
            ExitPin::Country { expected } => {
                self.locked_country = expected.as_ref().map(|c| c.to_ascii_uppercase());
            }
            ExitPin::Off | ExitPin::Ip { expected: None } => {}
        }
    }

    fn evaluate_last(&mut self) {
        if !self.pin.is_active() {
            self.gate = PinGate::Open;
            return;
        }
        let Some(verified) = self.last_verified.clone() else {
            self.gate = PinGate::Pending;
            return;
        };
        self.gate = match &self.pin {
            ExitPin::Off => PinGate::Open,
            ExitPin::Ip { expected } => self.eval_ip(*expected, &verified.observations),
            ExitPin::Country { .. } => self.eval_country(verified.located.country.as_deref()),
        };
    }

    fn eval_ip(&mut self, explicit: Option<IpAddr>, observations: &[Located]) -> PinGate {
        if observations.is_empty() {
            return PinGate::Unverified(Why::EchoUnreadable);
        }
        // Check same-family consistency across independent providers (catches rotating proxies).
        let mut obs_v4: Option<Ipv4Addr> = None;
        let mut obs_v6: Option<Ipv6Addr> = None;
        for obs in observations {
            match obs.ip {
                IpAddr::V4(v4) => match obs_v4 {
                    None => obs_v4 = Some(v4),
                    Some(prev) if prev == v4 => {}
                    Some(prev) => {
                        let expected = self.locked_v4.unwrap_or(prev);
                        return PinGate::Mismatch(PinMismatch {
                            mode: PinMode::Ip,
                            expected: expected.to_string(),
                            observed: v4.to_string(),
                        });
                    }
                },
                IpAddr::V6(v6) => match obs_v6 {
                    None => obs_v6 = Some(v6),
                    Some(prev) if prev == v6 => {}
                    Some(prev) => {
                        let expected = self.locked_v6.unwrap_or(prev);
                        return PinGate::Mismatch(PinMismatch {
                            mode: PinMode::Ip,
                            expected: expected.to_string(),
                            observed: v6.to_string(),
                        });
                    }
                },
            }
        }
        if let Some(exp) = explicit {
            return match exp {
                IpAddr::V4(exp_v4) => match obs_v4 {
                    Some(v4) if v4 == exp_v4 => PinGate::Open,
                    Some(v4) => PinGate::Mismatch(PinMismatch {
                        mode: PinMode::Ip,
                        expected: exp_v4.to_string(),
                        observed: v4.to_string(),
                    }),
                    None => PinGate::Mismatch(PinMismatch {
                        mode: PinMode::Ip,
                        expected: exp_v4.to_string(),
                        observed: obs_v6.map_or_else(|| "unknown".into(), |v6| v6.to_string()),
                    }),
                },
                IpAddr::V6(exp_v6) => match obs_v6 {
                    Some(v6) if v6 == exp_v6 => PinGate::Open,
                    Some(v6) => PinGate::Mismatch(PinMismatch {
                        mode: PinMode::Ip,
                        expected: exp_v6.to_string(),
                        observed: v6.to_string(),
                    }),
                    None => PinGate::Mismatch(PinMismatch {
                        mode: PinMode::Ip,
                        expected: exp_v6.to_string(),
                        observed: obs_v4.map_or_else(|| "unknown".into(), |v4| v4.to_string()),
                    }),
                },
            };
        }
        // Implicit lock-on-first-observe: tracks IPv4 and IPv6 independently so
        // dual-stack exits never false-positive flip-flop.
        if let Some(v4) = obs_v4 {
            match self.locked_v4 {
                None => self.locked_v4 = Some(v4),
                Some(exp) if exp == v4 => {}
                Some(exp) => {
                    return PinGate::Mismatch(PinMismatch {
                        mode: PinMode::Ip,
                        expected: exp.to_string(),
                        observed: v4.to_string(),
                    });
                }
            }
        }
        if let Some(v6) = obs_v6 {
            match self.locked_v6 {
                None => self.locked_v6 = Some(v6),
                Some(exp) if exp == v6 => {}
                Some(exp) => {
                    return PinGate::Mismatch(PinMismatch {
                        mode: PinMode::Ip,
                        expected: exp.to_string(),
                        observed: v6.to_string(),
                    });
                }
            }
        }
        PinGate::Open
    }

    fn eval_country(&mut self, resolved: Option<&str>) -> PinGate {
        let Some(cc) = resolved.map(str::to_ascii_uppercase) else {
            return PinGate::Unverified(Why::EchoUnreadable);
        };
        match &self.locked_country {
            None => {
                self.locked_country = Some(cc);
                PinGate::Open
            }
            Some(exp) if exp == &cc => PinGate::Open,
            Some(exp) => PinGate::Mismatch(PinMismatch {
                mode: PinMode::Country,
                expected: exp.clone(),
                observed: cc,
            }),
        }
    }
}

#[cfg(test)]
#[path = "pin_tests.rs"]
mod tests;
