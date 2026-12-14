//! `anclav ready <profile> [--json]`: combined isolation (`probe`) and network
//! reachability (`reach`) check with a 1-line summary and exit code 0 on ready.

use anclav_app::{
    IsolationCheck, MachinePhase, MachineReach, NetworkCheck, ProfileReadyReport, ReadyService, RuntimeStatus,
};
use anclav_domain::{HostOutcome, HostReach, NeededBy, ProfileId, redact};
use anclav_reach::ThroughExit;
use anclav_runtime_krun::HostMarkers;
use anclav_ssh::SshShell;
use anyhow::Result;
use clap::Args;
use serde_json::{Map, Value, json};

use crate::ctx::Ctx;

#[derive(Debug, Clone, Args)]
pub struct ReadyArgs {
    /// Profile id to check.
    pub id: String,
    /// Emit structured JSON output instead of human-readable lines.
    #[arg(long)]
    pub json: bool,
}

/// Runs the combined ready check and prints human or JSON output.
/// Returns `Ok(true)` when status is `ready`, or `Ok(false)` otherwise.
pub fn run(ctx: &Ctx, args: &ReadyArgs) -> Result<bool> {
    let pid = ProfileId::try_from(args.id.as_str())?;
    let profile = ctx.profile_service().get(&pid)?;
    if !profile.location.is_local() {
        ctx.prepare_secrets();
    }
    let status = ctx
        .runtime
        .status_for(&profile)
        .map_err(anyhow::Error::from_boxed)?;
    if profile.location.is_local()
        && matches!(
            status,
            RuntimeStatus::Running {
                phase: MachinePhase::Ready,
                reach: MachineReach::Local | MachineReach::Connected,
                ..
            }
        )
    {
        ctx.prepare_secrets();
    }
    let default_entry = ctx.settings.load().unwrap_or_default().default_entry;
    let ssh_sock = ctx.layout.run(&pid).join(anclav_vmm_protocol::ENTRY_SSH_SOCKET);
    let shell = SshShell {
        ssh: &ctx.ssh,
        runtime: &ctx.runtime,
        keys: &ctx.keys,
    };
    let svc = ReadyService {
        store: &ctx.profiles,
        vault: &*ctx.vault,
        exits: &ThroughExit,
        proxies: &ctx.proxies,
        runtime: &ctx.runtime,
        shell: &shell,
        host: &HostMarkers,
    };
    let report = svc.check_with_status(&pid, &status, &default_entry, Some(&ssh_sock))?;
    if args.json {
        println!("{}", serde_json::to_string_pretty(&to_json(&pid, &report))?);
    } else {
        for line in format_lines(&report) {
            println!("{line}");
        }
    }
    Ok(report.is_ready())
}

pub(crate) fn format_summary(report: &ProfileReadyReport) -> String {
    let status = report.status.code();
    let iso = match &report.isolation {
        IsolationCheck::Stopped => "machine is not running".to_owned(),
        IsolationCheck::Checked(r) => {
            let n = r.findings.len();
            if n == 1 {
                "1 leak".to_owned()
            } else {
                format!("{n} leaks")
            }
        }
    };
    let net = match &report.network {
        NetworkCheck::Offline => Some("offline".to_owned()),
        NetworkCheck::Skipped => match &report.isolation {
            IsolationCheck::Stopped => None,
            IsolationCheck::Checked(_) => Some("agents off".to_owned()),
        },
        NetworkCheck::ExitVerified => Some("exit verified".to_owned()),
        NetworkCheck::Tunnel => Some("wireguard tunnel".to_owned()),
        NetworkCheck::Tor => Some("tor network".to_owned()),
        NetworkCheck::Elsewhere => Some("remote server".to_owned()),
        NetworkCheck::ExitDown { why } => Some(format!("exit down ({})", sanitize(why))),
        NetworkCheck::Endpoints(hosts) if hosts.is_empty() => Some("no agent endpoints".to_owned()),
        NetworkCheck::Endpoints(hosts) => {
            let open = hosts
                .iter()
                .filter(|h| h.reached.outcome == HostOutcome::Open)
                .count();
            Some(format!("{open}/{} endpoints", hosts.len()))
        }
    };
    match net {
        Some(net_part) => format!("{status} · {iso} · {net_part} ({} ms)", report.elapsed_ms),
        None => format!("{status} · {iso} ({} ms)", report.elapsed_ms),
    }
}

pub(crate) fn format_lines(report: &ProfileReadyReport) -> Vec<String> {
    let mut lines = vec![format_summary(report)];
    if let IsolationCheck::Checked(privacy) = &report.isolation {
        for finding in &privacy.findings {
            lines.push(format!("  leak: {}", sanitize(&finding.to_string())));
        }
    }
    if let NetworkCheck::Endpoints(hosts) = &report.network {
        for host in hosts.iter().filter(|h| h.reached.outcome != HostOutcome::Open) {
            lines.push(format!("  endpoint: {}", format_host(host)));
        }
    }
    lines
}

fn format_host(h: &HostReach) -> String {
    let endpoint = format!("{}:{}", h.needed.host, h.needed.port);
    let outcome = h.reached.outcome.code();
    let mut notes = Vec::new();
    if let Some(why) = h.reached.why.as_deref().map(sanitize).filter(|s| !s.is_empty()) {
        notes.push(why);
    }
    if let Some(detail) = h
        .reached
        .detail
        .as_deref()
        .map(sanitize)
        .filter(|s| !s.is_empty())
        && notes.last().map(String::as_str) != Some(detail.as_str())
    {
        notes.push(detail);
    }
    let owners: Vec<String> = h
        .needed
        .by
        .iter()
        .map(|b| match b {
            NeededBy::Harness(harness) => harness.id().to_owned(),
            NeededBy::Endpoint(name) => name.as_str().to_owned(),
        })
        .collect();
    let by = if owners.is_empty() {
        String::new()
    } else {
        format!(" [{}]", owners.join(", "))
    };
    let reason = if notes.is_empty() {
        String::new()
    } else {
        format!(" ({})", notes.join(": "))
    };
    format!("{endpoint} {outcome}{reason}{by}")
}

pub(crate) fn to_json(id: &ProfileId, report: &ProfileReadyReport) -> Value {
    let isolation = match &report.isolation {
        IsolationCheck::Stopped => json!({
            "state": "stopped",
            "leaks": 0,
            "markersChecked": 0,
            "findings": [],
        }),
        IsolationCheck::Checked(privacy) => json!({
            "state": if privacy.ok() { "ok" } else { "fail" },
            "leaks": privacy.findings.len(),
            "markersChecked": privacy.markers_checked,
            "findings": privacy.findings.iter().map(|f| sanitize(&f.to_string())).collect::<Vec<_>>(),
        }),
    };
    let network = match &report.network {
        NetworkCheck::Offline => simple_net("offline", None),
        NetworkCheck::Skipped => simple_net("skipped", None),
        NetworkCheck::ExitVerified => simple_net("exitVerified", None),
        NetworkCheck::Tunnel => simple_net("tunnel", None),
        NetworkCheck::Tor => simple_net("tor", None),
        NetworkCheck::Elsewhere => simple_net("elsewhere", None),
        NetworkCheck::ExitDown { why } => simple_net("exitDown", Some(sanitize(why))),
        NetworkCheck::Endpoints(hosts) => {
            let reachable = hosts
                .iter()
                .filter(|h| h.reached.outcome == HostOutcome::Open)
                .count();
            json!({
                "state": "endpoints",
                "reachable": reachable,
                "total": hosts.len(),
                "hosts": hosts.iter().map(host_json).collect::<Vec<_>>(),
            })
        }
    };
    json!({
        "profile": id.as_str(),
        "status": report.status.code(),
        "elapsedMs": report.elapsed_ms,
        "isolation": isolation,
        "network": network,
    })
}

fn simple_net(state: &'static str, why: Option<String>) -> Value {
    let mut obj = Map::new();
    obj.insert("state".into(), Value::String(state.into()));
    obj.insert("reachable".into(), Value::from(0));
    obj.insert("total".into(), Value::from(0));
    if let Some(why) = why {
        obj.insert("why".into(), Value::String(why));
    }
    obj.insert("hosts".into(), Value::Array(Vec::new()));
    Value::Object(obj)
}

fn host_json(h: &HostReach) -> Value {
    let harnesses: Vec<&'static str> = h
        .needed
        .by
        .iter()
        .filter_map(|b| match b {
            NeededBy::Harness(h) => Some(h.id()),
            NeededBy::Endpoint(_) => None,
        })
        .collect();
    let endpoints: Vec<&str> = h
        .needed
        .by
        .iter()
        .filter_map(|b| match b {
            NeededBy::Endpoint(e) => Some(e.as_str()),
            NeededBy::Harness(_) => None,
        })
        .collect();
    let mut obj = Map::new();
    obj.insert("host".into(), Value::String(h.needed.host.clone()));
    obj.insert("port".into(), Value::from(h.needed.port));
    obj.insert("outcome".into(), Value::String(h.reached.outcome.code().into()));
    if let Some(why) = h.reached.why.as_deref().map(sanitize).filter(|s| !s.is_empty()) {
        obj.insert("why".into(), Value::String(why));
    }
    if let Some(detail) = h
        .reached
        .detail
        .as_deref()
        .map(sanitize)
        .filter(|s| !s.is_empty())
    {
        obj.insert("detail".into(), Value::String(detail));
    }
    obj.insert("harnesses".into(), json!(harnesses));
    obj.insert("endpoints".into(), json!(endpoints));
    Value::Object(obj)
}

fn sanitize(text: &str) -> String {
    redact(text)
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}') {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .trim()
        .to_owned()
}

#[cfg(test)]
#[path = "ready_tests.rs"]
mod tests;
