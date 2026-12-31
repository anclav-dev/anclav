//! Combined profile ready check: runs the guest isolation probe (`privacy_check`)
//! and the profile's exit / agent endpoint reachability check (`ReachService`) in
//! one pass without duplicating networking or host-marker logic.

use std::path::Path;
use std::time::Instant;

use anclav_domain::{
    EntryRoute, ExitAddress, ExitReach, HostOutcome, HostReach, Profile, ProfileId, PublicExit,
};

use crate::check::{PrivacyReport, privacy_check};
use crate::error::{AppError, NoAnswer, StepExt};
use crate::ports::{
    ExitReachability, GuestShell, HostFacts, MachinePhase, MachineReach, MachineRuntime, ProfileStore,
    ProxyStore, ProxyVault, RuntimeStatus, SecretVault,
};
use crate::reach::ReachService;
use crate::stored::load;

const PIN_MISMATCH_CODE: &str = "exitPinMismatch";
/// The exit gave no address when asked: nothing shows it carries traffic.
const EXIT_UNVERIFIED_CODE: &str = "exitUnverified";

/// Overall outcome of a profile ready check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadyStatus {
    /// Isolation passed with zero leaks and the exit was verified to carry traffic
    /// (or the profile is offline by design).
    Ready,
    /// Isolation passed with zero leaks, but an endpoint or exit needs attention.
    Warn,
    /// One or more host/device isolation leaks were found inside the running machine.
    Fail,
    /// The machine is not running, so the guest isolation probe could not run.
    Stopped,
}

impl ReadyStatus {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Warn => "warn",
            Self::Fail => "fail",
            Self::Stopped => "stopped",
        }
    }
}

/// Isolation half of a ready check (delegates to [`privacy_check`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IsolationCheck {
    /// The machine is not running.
    Stopped,
    /// The guest probe ran and was analyzed on the host.
    Checked(PrivacyReport),
}

impl IsolationCheck {
    pub fn leaks(&self) -> usize {
        match self {
            Self::Stopped => 0,
            Self::Checked(report) => report.findings.len(),
        }
    }

    pub fn markers_checked(&self) -> usize {
        match self {
            Self::Stopped => 0,
            Self::Checked(report) => report.markers_checked,
        }
    }

    pub fn is_ok(&self) -> bool {
        matches!(self, Self::Checked(report) if report.ok())
    }
}

/// Network / endpoint reachability half of a ready check (delegates to [`ReachService`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetworkCheck {
    /// Profile has `Exit::None` (intentionally offline).
    Offline,
    /// Endpoint check was skipped: the machine is stopped.
    Skipped,
    /// Running machine's exit connectivity was already verified without probing agent endpoints.
    ExitVerified,
    /// WireGuard tunnel exit (carries packets directly without per-host proxy rules).
    Tunnel,
    /// Embedded Tor exit (traffic routes through Tor while running).
    Tor,
    /// Remote server profile (exit is checked from its server, not this host).
    Elsewhere,
    /// Agent endpoints checked through `ReachService` along the profile's `Entry -> Exit` path.
    Endpoints(Vec<HostReach>),
    /// Running machine's exit is down, paused by an exit pin mismatch, or could not
    /// be verified just now (its address lookup through the exit failed).
    ExitDown { why: String },
}

/// Combined isolation and network reachability report for one profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileReadyReport {
    pub status: ReadyStatus,
    pub isolation: IsolationCheck,
    pub network: NetworkCheck,
    pub elapsed_ms: u64,
}

impl ProfileReadyReport {
    pub fn is_ready(&self) -> bool {
        self.status == ReadyStatus::Ready
    }

    pub fn leaks(&self) -> usize {
        self.isolation.leaks()
    }

    /// `(reachable, total)` counts when agent endpoints were checked.
    pub fn endpoints_counts(&self) -> Option<(usize, usize)> {
        let NetworkCheck::Endpoints(hosts) = &self.network else {
            return None;
        };
        let open = hosts
            .iter()
            .filter(|h| h.reached.outcome == HostOutcome::Open)
            .count();
        Some((open, hosts.len()))
    }
}

/// Derives the overall [`ReadyStatus`] from isolation and network outcomes.
pub fn compute_status(isolation: &IsolationCheck, network: &NetworkCheck) -> ReadyStatus {
    match isolation {
        IsolationCheck::Stopped => ReadyStatus::Stopped,
        IsolationCheck::Checked(report) if !report.ok() => ReadyStatus::Fail,
        IsolationCheck::Checked(_) => match network {
            NetworkCheck::Offline
            | NetworkCheck::ExitVerified
            | NetworkCheck::Tunnel
            | NetworkCheck::Tor
            | NetworkCheck::Elsewhere => ReadyStatus::Ready,
            NetworkCheck::Endpoints(hosts) => {
                if hosts.iter().all(|h| h.reached.outcome == HostOutcome::Open) {
                    ReadyStatus::Ready
                } else {
                    ReadyStatus::Warn
                }
            }
            NetworkCheck::Skipped | NetworkCheck::ExitDown { .. } => ReadyStatus::Warn,
        },
    }
}

/// Orchestrates [`privacy_check`] and [`ReachService`] into a single [`ProfileReadyReport`].
#[derive(Debug)]
pub struct ReadyService<'a, S, V, X, P, R, Sh, H, B> {
    pub servers: &'a B,
    pub store: &'a S,
    pub vault: &'a V,
    pub exits: &'a X,
    pub proxies: &'a P,
    pub runtime: &'a R,
    pub shell: &'a Sh,
    pub host: &'a H,
}

impl<S, V, X, P, R, Sh, H, B: crate::ServerStore> ReadyService<'_, S, V, X, P, R, Sh, H, B>
where
    S: ProfileStore,
    V: SecretVault + ProxyVault,
    X: ExitReachability,
    P: ProxyStore,
    R: MachineRuntime,
    Sh: GuestShell,
    H: HostFacts,
{
    /// Runs the combined isolation + reachability ready check for `id`.
    pub fn check(
        &self,
        id: &ProfileId,
        default_entry: &EntryRoute,
        ssh_socket: Option<&Path>,
    ) -> Result<ProfileReadyReport, AppError> {
        let status = self.runtime.status(id).step("check machine status")?;
        self.check_with_status(id, &status, default_entry, ssh_socket)
    }

    /// Runs the combined ready check using a previously fetched [`RuntimeStatus`]
    /// so callers avoid redundant status queries.
    pub fn check_with_status(
        &self,
        id: &ProfileId,
        status: &RuntimeStatus,
        default_entry: &EntryRoute,
        ssh_socket: Option<&Path>,
    ) -> Result<ProfileReadyReport, AppError> {
        let started = Instant::now();
        let profile = load(self.store, id)?;
        if matches!(
            status,
            RuntimeStatus::Running {
                reach: MachineReach::Unreachable { .. },
                ..
            }
        ) {
            return Err(AppError::at(
                "reach the machine",
                Box::new(NoAnswer("the machine's server is currently unreachable".into())),
            ));
        }
        let running = matches!(
            status,
            RuntimeStatus::Running {
                phase: MachinePhase::Ready,
                ..
            }
        );
        if !running {
            let network = if matches!(profile.exit, PublicExit::None) {
                NetworkCheck::Offline
            } else {
                NetworkCheck::Skipped
            };
            return Ok(ProfileReadyReport {
                status: ReadyStatus::Stopped,
                isolation: IsolationCheck::Stopped,
                network,
                elapsed_ms: elapsed_ms(started),
            });
        }
        let report = privacy_check(&profile, self.shell, self.host)?;
        let isolation = IsolationCheck::Checked(report);
        let network = self.check_network(&profile, status, default_entry, ssh_socket)?;
        let overall = compute_status(&isolation, &network);
        Ok(ProfileReadyReport {
            status: overall,
            isolation,
            network,
            elapsed_ms: elapsed_ms(started),
        })
    }

    fn check_network(
        &self,
        profile: &Profile,
        runtime_status: &RuntimeStatus,
        default_entry: &EntryRoute,
        ssh_socket: Option<&Path>,
    ) -> Result<NetworkCheck, AppError> {
        if matches!(profile.exit, PublicExit::None) {
            return Ok(NetworkCheck::Offline);
        }
        if let Some(why) = runtime_status.exit_down() {
            return Ok(NetworkCheck::ExitDown { why: why.to_owned() });
        }
        if runtime_status.pin_mismatch().is_some() {
            return Ok(NetworkCheck::ExitDown {
                why: PIN_MISMATCH_CODE.to_owned(),
            });
        }
        if !profile.agents_enabled {
            return Ok(self.non_agent_network(profile));
        }
        let reach = ReachService {
            servers: self.servers,
            store: self.store,
            vault: self.vault,
            exits: self.exits,
            proxies: self.proxies,
        }
        .check_with_entry(&profile.id, default_entry, ssh_socket)?;
        Ok(match reach {
            ExitReach::NoExit => NetworkCheck::Offline,
            ExitReach::Tunnel => self.verify_exit(&profile.id, NetworkCheck::Tunnel),
            ExitReach::Tor => self.verify_exit(&profile.id, NetworkCheck::Tor),
            ExitReach::Elsewhere => NetworkCheck::Elsewhere,
            ExitReach::Checked(hosts) if hosts.is_empty() => {
                self.verify_exit(&profile.id, NetworkCheck::ExitVerified)
            }
            ExitReach::Checked(hosts) => NetworkCheck::Endpoints(hosts),
        })
    }

    fn non_agent_network(&self, profile: &Profile) -> NetworkCheck {
        if !profile.location.is_local() {
            return NetworkCheck::Elsewhere;
        }
        match profile.exit {
            PublicExit::None => NetworkCheck::Offline,
            PublicExit::WireGuard(_) => self.verify_exit(&profile.id, NetworkCheck::Tunnel),
            PublicExit::Tor(_) => self.verify_exit(&profile.id, NetworkCheck::Tor),
            PublicExit::System
            | PublicExit::Http(_)
            | PublicExit::Socks5(_)
            | PublicExit::Saved { .. }
            | PublicExit::Ssh(_) => self.verify_exit(&profile.id, NetworkCheck::ExitVerified),
        }
    }

    /// Whether the exit carries traffic now: its address is looked up through it
    /// again (the person asked whether the profile is ready). A proxy that takes the
    /// connection but refuses every request (a used-up plan) fails the lookup, so
    /// anything short of an address found is not ready; `verified` is what a found
    /// address reads as.
    fn verify_exit(&self, id: &ProfileId, verified: NetworkCheck) -> NetworkCheck {
        match self.runtime.exit_address(id, true) {
            Ok(Some(ExitAddress::Found { .. })) => verified,
            Ok(Some(ExitAddress::Unknown { why, .. })) => NetworkCheck::ExitDown { why },
            Ok(None) | Err(_) => NetworkCheck::ExitDown {
                why: EXIT_UNVERIFIED_CODE.to_owned(),
            },
        }
    }
}

fn elapsed_ms(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
#[path = "ready_tests.rs"]
mod tests;
