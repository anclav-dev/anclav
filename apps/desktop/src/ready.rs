//! Combined profile ready check command (`profile_ready_check`) and structured view.
//! Reuses `anclav_app::ReadyService` (`privacy_check` + `ReachService`) off the main thread.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::AppHandle;
use anclav_app::{
    IsolationCheck, MachinePhase, MachineReach, NetworkCheck, ProfileReadyReport, ReadyService, RuntimeStatus,
};
use anclav_domain::{EventKind, HostOutcome, MachineEvent};
use anclav_reach::ThroughExit;
use anclav_runtime_krun::HostMarkers;
use anclav_ssh::SshShell;
use serde::Serialize;

use crate::error::{CommandError, CommandResult};
use crate::off_main;
use crate::reach::{HostView, host_view};
use crate::views::{self, FindingView};

/// Compact, structured ready check result for the Overview row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadyCheckView {
    /// `ready`, `warn`, `fail`, or `stopped`.
    pub status: &'static str,
    pub isolation: IsolationView,
    pub network: NetworkReadyView,
    pub elapsed_ms: u64,
    /// Seconds since the Unix epoch.
    pub at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IsolationView {
    /// `ok`, `fail`, or `stopped`.
    pub state: &'static str,
    pub leaks: usize,
    pub checks: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<FindingView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkReadyView {
    /// `endpoints`, `offline`, `exitVerified`, `skipped`, `tunnel`, `tor`, `elsewhere`, or `exitDown`.
    pub state: &'static str,
    pub reachable: usize,
    pub total: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hosts: Vec<HostView>,
}

pub(crate) fn view(report: &ProfileReadyReport, at: u64) -> ReadyCheckView {
    let isolation = match &report.isolation {
        IsolationCheck::Stopped => IsolationView {
            state: "stopped",
            leaks: 0,
            checks: 0,
            findings: Vec::new(),
        },
        IsolationCheck::Checked(privacy) => IsolationView {
            state: if privacy.ok() { "ok" } else { "fail" },
            leaks: privacy.findings.len(),
            checks: privacy.markers_checked,
            findings: privacy.findings.iter().map(views::finding).collect(),
        },
    };
    let network = match &report.network {
        NetworkCheck::Offline => simple_network("offline", None),
        NetworkCheck::Skipped => simple_network("skipped", None),
        NetworkCheck::ExitVerified => simple_network("exitVerified", None),
        NetworkCheck::Tunnel => simple_network("tunnel", None),
        NetworkCheck::Tor => simple_network("tor", None),
        NetworkCheck::Elsewhere => simple_network("elsewhere", None),
        NetworkCheck::ExitDown { why } => simple_network("exitDown", Some(why.clone())),
        NetworkCheck::Endpoints(hosts) => {
            let reachable = hosts
                .iter()
                .filter(|h| h.reached.outcome == HostOutcome::Open)
                .count();
            NetworkReadyView {
                state: "endpoints",
                reachable,
                total: hosts.len(),
                why: None,
                hosts: hosts.iter().map(host_view).collect(),
            }
        }
    };
    ReadyCheckView {
        status: report.status.code(),
        isolation,
        network,
        elapsed_ms: report.elapsed_ms,
        at,
    }
}

fn simple_network(state: &'static str, why: Option<String>) -> NetworkReadyView {
    NetworkReadyView {
        state,
        reachable: 0,
        total: 0,
        why,
        hosts: Vec::new(),
    }
}

/// Runs the combined isolation (`probe`) + network (`reach`) ready check off the main thread.
#[tauri::command]
pub async fn profile_ready_check(app: AppHandle, id: String) -> CommandResult<ReadyCheckView> {
    off_main::run(app, move |app, shared| {
        let core = &shared.core;
        let profile = core.profile(&id)?;
        core.prepare_secrets();
        let status = core.runtime.status_for(&profile).map_err(CommandError::failed)?;
        if matches!(
            status,
            RuntimeStatus::Running {
                phase: MachinePhase::Ready,
                reach: MachineReach::Local | MachineReach::Connected,
                ..
            }
        ) {
            // A missing command line is reported before ssh tries to run it, without re-querying status.
            core.login_config(&profile)?;
        }
        let default_entry = core.settings()?.default_entry;
        let ssh_sock = core
            .layout
            .run(&profile.id)
            .join(anclav_vmm_protocol::ENTRY_SSH_SOCKET);
        let shell = SshShell {
            ssh: &core.ssh,
            runtime: &core.runtime,
            keys: &core.keys,
        };
        let svc = ReadyService {
            servers: &core.servers,
            store: &core.profiles,
            vault: &*core.vault,
            exits: &ThroughExit,
            proxies: &core.proxies,
            runtime: &core.runtime,
            shell: &shell,
            host: &HostMarkers,
        };
        let report = svc.check_with_status(&profile.id, &status, &default_entry, Some(&ssh_sock))?;
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        if let IsolationCheck::Checked(privacy) = &report.isolation {
            let check = views::check(privacy, at);
            shared.machines.set_check(&id, check.clone());
            let event = MachineEvent::new(EventKind::PrivacyChecked)
                .fact("findings", check.findings.len().to_string());
            crate::events::record(app, core, &profile.id, event);
        }
        if let Some((open, total)) = report.endpoints_counts() {
            crate::events::reach(app, core, &profile.id, total, open);
        }
        Ok(view(&report, at))
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use anclav_app::{Finding, HostValue, PrivacyReport, ReadyStatus};
    use anclav_domain::{Harness, HostReach, NeededBy, NeededHost, Reached};

    use super::*;

    fn clean_privacy() -> PrivacyReport {
        PrivacyReport {
            facts: BTreeMap::from([("ipv4".into(), "10.0.2.15/24".into())]),
            findings: Vec::new(),
            markers_checked: 18,
        }
    }

    #[test]
    fn ready_view_omits_guest_facts_and_redacts_endpoint_details() {
        let report = ProfileReadyReport {
            status: ReadyStatus::Warn,
            isolation: IsolationCheck::Checked(clean_privacy()),
            network: NetworkCheck::Endpoints(vec![
                HostReach {
                    needed: NeededHost {
                        host: "claude.ai".into(),
                        port: 443,
                        by: vec![NeededBy::Harness(Harness::ClaudeCode)],
                    },
                    reached: Reached {
                        outcome: HostOutcome::Open,
                        why: None,
                        detail: None,
                    },
                },
                HostReach {
                    needed: NeededHost {
                        host: "api.anthropic.com".into(),
                        port: 443,
                        by: vec![NeededBy::Harness(Harness::ClaudeCode)],
                    },
                    reached: Reached {
                        outcome: HostOutcome::Refused,
                        why: None,
                        detail: Some("denied via socks5://user:top-secret-pw@proxy.example:1080".into()),
                    },
                },
            ]),
            elapsed_ms: 412,
        };
        let rendered = view(&report, 1_700_000_000);
        assert_eq!(rendered.status, "warn");
        assert_eq!(rendered.isolation.state, "ok");
        assert_eq!(rendered.isolation.leaks, 0);
        assert_eq!(rendered.network.state, "endpoints");
        assert_eq!((rendered.network.reachable, rendered.network.total), (1, 2));
        let json = serde_json::to_string(&rendered).unwrap();
        assert!(
            !json.contains("10.0.2.15"),
            "guest facts must not serialize: {json}"
        );
        assert!(
            !json.contains("top-secret-pw"),
            "secrets must be redacted: {json}"
        );
    }

    #[test]
    fn ready_view_serializes_stopped_offline_and_leak_states() {
        let stopped = view(
            &ProfileReadyReport {
                status: ReadyStatus::Stopped,
                isolation: IsolationCheck::Stopped,
                network: NetworkCheck::Offline,
                elapsed_ms: 2,
            },
            100,
        );
        assert_eq!(stopped.status, "stopped");
        assert_eq!(stopped.isolation.state, "stopped");
        assert_eq!(stopped.network.state, "offline");

        let leak = view(
            &ProfileReadyReport {
                status: ReadyStatus::Fail,
                isolation: IsolationCheck::Checked(PrivacyReport {
                    facts: BTreeMap::new(),
                    findings: vec![Finding::HostValue {
                        what: HostValue::User,
                        value: "alice".into(),
                    }],
                    markers_checked: 12,
                }),
                network: NetworkCheck::ExitVerified,
                elapsed_ms: 220,
            },
            100,
        );
        assert_eq!(leak.status, "fail");
        assert_eq!(leak.isolation.state, "fail");
        assert_eq!(leak.isolation.leaks, 1);
        assert_eq!(leak.isolation.findings.len(), 1);
        assert_eq!(leak.network.state, "exitVerified");
    }
}
