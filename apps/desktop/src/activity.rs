//! What a machine did and what it shows: its recent connections, what its
//! settings refused today, where its exit is, and the privacy check
//! (`anclav_app::privacy_check`, the same one `anclav probe` runs).

use std::time::{SystemTime, UNIX_EPOCH};

use anclav_app::{Blocked, Connection, ConnectionLog, ConnectionOutcome, privacy_check};
use anclav_domain::{EventKind, ExitAddress, Harness, MachineEvent};
use anclav_runtime_krun::HostMarkers;
use anclav_ssh::SshShell;
use serde::Serialize;
use tauri::AppHandle;

use crate::error::CommandResult;
use crate::off_main;
use crate::views::{self, CheckView};

/// The most rows one call sends; the page asks for a page more at a time.
const MOST_ROWS: usize = 10_000;

/// The newest `limit` connections (`refused`: refusals alone), newest first.
#[tauri::command]
pub async fn list_connections(
    app: AppHandle,
    id: String,
    limit: usize,
    refused: bool,
) -> CommandResult<Vec<ConnectionRow>> {
    off_main::run(app, move |_, shared| {
        let id = views::profile_id(&id)?;
        let logs = &shared.core.logs;
        let limit = limit.min(MOST_ROWS);
        let rows = if refused {
            logs.refused(&id, limit)?
        } else {
            logs.recent(&id, limit)?
        };
        Ok(rows.iter().map(connection).collect())
    })
    .await
}

/// What the presets and the profile's own list refused since `since` (the
/// page's local midnight, in seconds since the Unix epoch).
#[tauri::command]
pub async fn blocked_since(app: AppHandle, id: String, since: f64) -> CommandResult<BlockedView> {
    off_main::run(app, move |_, shared| {
        let id = views::profile_id(&id)?;
        Ok(blocked(&shared.core.logs.blocked_since(&id, since)?))
    })
    .await
}

/// Where the running machine's exit is: what it asked as it started, or
/// (`again`) one more request through the exit. None while it is stopped.
#[tauri::command]
pub async fn exit_address(app: AppHandle, id: String, again: bool) -> CommandResult<Option<ExitAddressView>> {
    off_main::run(app, move |_, shared| {
        let id = views::profile_id(&id)?;
        let found = shared.core.machines().exit_address(&id, again)?;
        Ok(found.map(|a| address(&a)))
    })
    .await
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockedView {
    pub count: u64,
    /// What refused the most: a preset by its harness's name, or a host.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub most: Option<String>,
}

fn blocked(b: &Blocked) -> BlockedView {
    BlockedView {
        count: b.count,
        most: b.most.as_ref().map(crate::overview::refuser_name),
    }
}

/// Where the exit is: its address and country, or why that is not known (a
/// code the page words).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExitAddressView {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ip: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    /// The city, when the echo service named it (asked through the exit).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub city: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// What happened, in English, to copy.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

fn address(a: &ExitAddress) -> ExitAddressView {
    match a {
        ExitAddress::Found {
            ip, country, city, ..
        } => ExitAddressView {
            ip: Some(ip.to_string()),
            country: country.clone(),
            city: city.clone(),
            why: None,
            detail: None,
        },
        ExitAddress::Unknown { why, detail } => ExitAddressView {
            ip: None,
            country: None,
            city: None,
            why: Some(why.clone()),
            detail: detail.clone(),
        },
    }
}

/// Runs in the machine over ssh (a second or two).
#[tauri::command]
pub async fn run_check(app: AppHandle, id: String) -> CommandResult<CheckView> {
    off_main::run(app, move |app, shared| {
        let core = &shared.core;
        let profile = core.profile(&id)?;
        // A missing command line is reported before ssh tries to run it.
        core.login(&profile)?;
        let shell = SshShell {
            ssh: &core.ssh,
            runtime: &core.runtime,
            keys: &core.keys,
        };
        let report = privacy_check(&profile, &shell, &HostMarkers)?;
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let check = views::check(&report, at);
        shared.machines.set_check(&id, check.clone());
        // How many, never what: a finding names this computer's own values.
        let event =
            MachineEvent::new(EventKind::PrivacyChecked).fact("findings", check.findings.len().to_string());
        crate::events::record(app, core, &profile.id, event);
        Ok(check)
    })
    .await
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionRow {
    /// Seconds since the Unix epoch.
    pub at: f64,
    pub host: String,
    /// None for a name lookup, which has no port.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    pub bytes: u64,
    pub verdict: &'static str,
    /// Why it did not go out: a code the page words (`anclav_net::Why::code`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// The preset that refused it, by its harness's name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<&'static str>,
    /// Which hop (`"entry"` or `"exit"`) failed when known (ADR 0029).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hop: Option<String>,
}

pub fn connection(c: &Connection) -> ConnectionRow {
    let (host, port) = match c.dest.rsplit_once(':') {
        Some((h, p)) => (h.trim_matches(['[', ']']).to_owned(), p.parse().ok()),
        // A refused lookup logs the name alone.
        None => (c.dest.clone(), None),
    };
    let (verdict, bytes, not_out) = match &c.outcome {
        ConnectionOutcome::Allowed { sent, received, .. } => ("allowed", sent + received, None),
        ConnectionOutcome::Refused(n) => ("refused", 0, Some(n)),
        ConnectionOutcome::Failed(n) => ("failed", 0, Some(n)),
    };
    ConnectionRow {
        at: c.at,
        host,
        port,
        bytes,
        verdict,
        why: not_out.map(|n| n.why.clone()),
        preset: not_out
            .and_then(|n| n.preset.as_deref())
            .and_then(Harness::from_id)
            .map(Harness::title),
        hop: not_out.and_then(|n| n.hop.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anclav_app::{NotOut, Refuser};

    #[test]
    fn a_connection_row_splits_host_and_port_and_sums_bytes() {
        let c = Connection {
            at: 1.0,
            dest: "[2001:db8::1]:443".into(),
            outcome: ConnectionOutcome::Allowed {
                sent: 1,
                received: 2,
                open: false,
            },
        };
        let row = connection(&c);
        assert_eq!(
            (row.host.as_str(), row.port, row.bytes),
            ("2001:db8::1", Some(443), 3)
        );
        let refused = connection(&Connection {
            at: 2.0,
            dest: "192.168.1.1:80".into(),
            outcome: ConnectionOutcome::Refused(NotOut {
                why: "blockedByPreset".into(),
                preset: Some("claude-code".into()),
                hop: None,
            }),
        });
        assert_eq!(
            (refused.verdict, refused.why.as_deref(), refused.preset),
            ("refused", Some("blockedByPreset"), Some("Claude Code"))
        );
    }

    #[test]
    fn the_most_blocked_is_a_harness_by_name_or_a_host() {
        let by_preset = blocked(&Blocked {
            count: 3,
            most: Some(Refuser::Preset("claude-code".into())),
        });
        assert_eq!(by_preset.most.as_deref(), Some("Claude Code"));
        let by_list = blocked(&Blocked {
            count: 1,
            most: Some(Refuser::Host("ads.example".into())),
        });
        assert_eq!(by_list.most.as_deref(), Some("ads.example"));
        let json = serde_json::to_string(&address(&ExitAddress::Unknown {
            why: "noExit".into(),
            detail: None,
        }))
        .unwrap();
        assert_eq!(json, r#"{"why":"noExit"}"#);
        let refused = address(&ExitAddress::Unknown {
            why: "proxyFailed".into(),
            detail: Some("proxy: the proxy answered 2 (not allowed by its rules)".into()),
        });
        assert_eq!(
            serde_json::to_value(refused).unwrap()["detail"],
            "proxy: the proxy answered 2 (not allowed by its rules)"
        );
    }

    #[test]
    fn a_refused_lookup_is_a_name_without_a_port() {
        let lookup = connection(&Connection {
            at: 3.0,
            dest: "printer.local".into(),
            outcome: ConnectionOutcome::Refused(NotOut {
                why: "localName".into(),
                preset: None,
                hop: None,
            }),
        });
        assert_eq!((lookup.host.as_str(), lookup.port), ("printer.local", None));
        let json = serde_json::to_string(&lookup).unwrap();
        assert!(!json.contains("port"), "{json}");
    }
}
