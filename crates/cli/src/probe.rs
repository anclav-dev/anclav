//! `anclav probe`: guest privacy check (`anclav_app::privacy_check`) or
//! `--reputation` exit IP quality check (`anclav_reach::check_ip_quality`,
//! routed strictly through the profile's exit without starting any VM).

use std::os::unix::fs::DirBuilderExt as _;
use std::path::{Path, PathBuf};

use anclav_app::{PrivacyReport, load_reputation_keys, privacy_check, resolve_profile_ip_quality_route};
use anclav_domain::{Profile, ProfileId, redacted_shown};
use anclav_reach::{
    IpQualityReport, IpQualityVerdict, NetworkType, ProviderId, ProviderStatus, ReputationApiKeys,
    check_ip_quality,
};
use anclav_runtime_krun::HostMarkers;
use anclav_ssh::SshShell;
use anyhow::Result;
use clap::Args;
use rand::Rng as _;
use serde_json::json;

use crate::ctx::Ctx;

#[derive(Debug, Clone, Args)]
pub struct ProbeArgs {
    pub id: String,
    /// Check exit IP reputation/quality through the profile's exit without starting the VM.
    #[arg(long)]
    pub reputation: bool,
    /// Print machine-readable JSON (used with --reputation).
    #[arg(long)]
    pub json: bool,
}

pub fn dispatch(ctx: &Ctx, args: &ProbeArgs) -> Result<()> {
    let pid = ProfileId::try_from(args.id.as_str())?;
    if args.reputation {
        run_reputation(ctx, &pid, args.json)
    } else {
        run(ctx, &ctx.profile_service().get(&pid)?)
    }
}

/// Fails when a value of this host shows in the machine.
pub fn run(ctx: &Ctx, profile: &Profile) -> Result<()> {
    if !profile.location.is_local() {
        ctx.prepare_secrets_for_profile(profile);
        // Ensure the server master and forwarded `ssh.sock` are active before probing.
        let _ = ctx.runtime.status_for(profile);
    }
    let shell = SshShell {
        ssh: &ctx.ssh,
        runtime: &ctx.runtime,
        keys: &ctx.keys,
    };
    let report = privacy_check(profile, &shell, &HostMarkers)?;
    for line in format_privacy_lines(&report) {
        println!("{line}");
    }
    if !report.ok() {
        anyhow::bail!("host values found in the guest");
    }
    Ok(())
}

fn format_privacy_lines(report: &PrivacyReport) -> Vec<String> {
    let mut lines = Vec::with_capacity(report.facts.len() + report.findings.len() + 3);
    lines.push("What the machine says about itself:".to_owned());
    for (k, v) in &report.facts {
        let key = redacted_shown(k);
        let val = redacted_shown(v);
        lines.push(format!("  {key:<16} {val}"));
    }
    lines.push(String::new());
    if report.ok() {
        lines.push(format!(
            "No host value found in the guest ({} markers checked).",
            report.markers_checked
        ));
    } else {
        for l in &report.findings {
            lines.push(format!("LEAK: {}", redacted_shown(&l.to_string())));
        }
    }
    lines
}

/// Ephemeral `0o700` directory for one IP-quality check, removed on drop so
/// separate profiles never share persistent Tor state or entry guards.
struct EphemeralTorDir(PathBuf);

impl EphemeralTorDir {
    fn create() -> std::io::Result<Self> {
        let base = std::env::temp_dir();
        for _ in 0..16 {
            let path = base.join(format!(
                "anclav-tor-reputation-{:032x}",
                rand::rng().random::<u128>()
            ));
            match std::fs::DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
        Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "failed to allocate unique ephemeral Tor directory",
        ))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for EphemeralTorDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Checks exit IP reputation through the profile's configured exit (fail-closed,
/// never falls back to direct host internet, and requires no running VM).
pub fn run_reputation(ctx: &Ctx, id: &ProfileId, as_json: bool) -> Result<()> {
    ctx.prepare_secrets();
    let default_entry = ctx
        .settings
        .load()
        .map_err(anyhow::Error::from_boxed)?
        .default_entry;
    let ssh_sock = ctx.layout.run(id).join(anclav_vmm_protocol::ENTRY_SSH_SOCKET);
    let ssh_opt = ssh_sock.exists().then_some(ssh_sock.as_path());
    let (entry, exit) = resolve_profile_ip_quality_route(
        id,
        &default_entry,
        ssh_opt,
        &ctx.profiles,
        &ctx.proxies,
        &*ctx.vault,
    )?;
    let stored = load_reputation_keys(&*ctx.vault)?;
    let keys = ReputationApiKeys {
        ipqs: stored.ipqs,
        ipdata: stored.ipdata,
        abuseipdb: stored.abuseipdb,
    };
    let tor_dir = EphemeralTorDir::create()?;
    let report = check_ip_quality(&entry, &exit, tor_dir.path(), &keys)?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&report_json(&report))?);
    } else {
        print_reputation(&report);
    }
    Ok(())
}

const fn verdict_label(v: IpQualityVerdict) -> &'static str {
    match v {
        IpQualityVerdict::CleanIsp => "Clean ISP",
        IpQualityVerdict::Datacenter => "Datacenter / Hosting IP",
        IpQualityVerdict::HighRisk => "High risk (flagged)",
    }
}

const fn network_label(nt: NetworkType) -> &'static str {
    match nt {
        NetworkType::Isp => "ISP",
        NetworkType::Datacenter => "Datacenter",
        NetworkType::Mobile => "Mobile",
        NetworkType::Tor => "Tor",
        NetworkType::Unknown => "Unknown",
    }
}

const fn provider_label(p: ProviderId) -> &'static str {
    match p {
        ProviderId::IpApiIs => "ipapi.is",
        ProviderId::ProxyCheck => "proxycheck.io",
        ProviderId::IpInfo => "ipinfo.io",
        ProviderId::IpWhoIs => "ipwho.is",
        ProviderId::Ipqs => "IPQS",
        ProviderId::IpData => "ipdata.co",
        ProviderId::AbuseIpDb => "AbuseIPDB",
    }
}

const fn status_label(s: ProviderStatus) -> &'static str {
    match s {
        ProviderStatus::Ok => "ok",
        ProviderStatus::RateLimited => "rate-limited",
        ProviderStatus::TimedOut => "timed-out",
        ProviderStatus::InvalidKey => "invalid-key",
        ProviderStatus::Unavailable => "unavailable",
    }
}

fn active_flags(r: &IpQualityReport) -> Vec<&'static str> {
    let mut out = Vec::new();
    if r.flags.datacenter {
        out.push("datacenter");
    }
    if r.flags.vpn {
        out.push("vpn");
    }
    if r.flags.proxy {
        out.push("proxy");
    }
    if r.flags.tor {
        out.push("tor");
    }
    if r.flags.abuser {
        out.push("Abuse-listed");
    }
    if r.flags.mobile {
        out.push("mobile");
    }
    out
}

fn format_reputation_lines(r: &IpQualityReport) -> Vec<String> {
    let mut lines = Vec::new();
    lines.push(format!(
        "Verdict:  {} (risk {}/100)",
        verdict_label(r.verdict),
        r.risk_score
    ));
    lines.push(format!("Exit IP:  {}", redacted_shown(&r.ip)));
    lines.push(format!("Network:  {}", network_label(r.network_type)));
    if let Some(cc) = &r.country {
        let cc = redacted_shown(cc);
        let tz = r
            .timezone
            .as_deref()
            .map_or_else(|| "-".to_owned(), redacted_shown);
        lines.push(format!("Location: {cc} · {tz}"));
    }
    if r.asn.is_some() || r.org.is_some() {
        let asn = r
            .asn
            .as_deref()
            .map_or_else(|| "-".to_owned(), redacted_shown);
        let org = r.org.as_deref().map_or_else(String::new, redacted_shown);
        lines.push(format!("ASN/Org:  {asn} {org}"));
    }
    let flags = active_flags(r);
    lines.push(format!(
        "Flags:    {}",
        if flags.is_empty() {
            "none".to_owned()
        } else {
            flags.join(", ")
        }
    ));
    if r.consistency.country_mismatch {
        let countries: Vec<String> = r
            .consistency
            .countries
            .iter()
            .map(|c| redacted_shown(c))
            .collect();
        lines.push(format!(
            "Warning:  country mismatch across databases ({})",
            countries.join(" vs ")
        ));
    }
    if r.consistency.timezone_mismatch {
        let timezones: Vec<String> = r
            .consistency
            .timezones
            .iter()
            .map(|tz| redacted_shown(tz))
            .collect();
        lines.push(format!(
            "Warning:  timezone mismatch across databases ({})",
            timezones.join(" vs ")
        ));
    }
    lines.push(String::new());
    lines.push("Providers:".to_owned());
    for p in &r.providers {
        let score = p
            .risk_score
            .map_or_else(|| "-".to_owned(), |s| format!("{s}/100"));
        let geo = p
            .country
            .as_deref()
            .map_or_else(|| "-".to_owned(), redacted_shown);
        let note = p.error.as_deref().map_or_else(String::new, redacted_shown);
        lines.push(format!(
            "  {:<14} {:<12} risk={:<7} geo={:<4} {note}",
            provider_label(p.id),
            status_label(p.status),
            score,
            geo
        ));
    }
    lines
}

fn print_reputation(r: &IpQualityReport) {
    for line in format_reputation_lines(r) {
        println!("{line}");
    }
}

fn report_json(r: &IpQualityReport) -> serde_json::Value {
    let providers: Vec<_> = r
        .providers
        .iter()
        .map(|p| {
            json!({
                "provider": provider_label(p.id),
                "status": status_label(p.status),
                "ip": p.ip,
                "country": p.country,
                "timezone": p.timezone,
                "asn": p.asn,
                "org": p.org,
                "networkType": network_label(p.network_type),
                "riskScore": p.risk_score,
                "error": p.error,
            })
        })
        .collect();
    json!({
        "ip": r.ip,
        "verdict": verdict_label(r.verdict),
        "networkType": network_label(r.network_type),
        "riskScore": r.risk_score,
        "country": r.country,
        "timezone": r.timezone,
        "asn": r.asn,
        "org": r.org,
        "flags": active_flags(r),
        "consistency": {
            "countries": r.consistency.countries,
            "timezones": r.consistency.timezones,
            "countryMismatch": r.consistency.country_mismatch,
            "timezoneMismatch": r.consistency.timezone_mismatch,
        },
        "providers": providers,
    })
}

#[cfg(test)]
#[path = "probe_tests.rs"]
mod tests;
