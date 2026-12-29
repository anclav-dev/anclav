//! On-demand exit / saved-proxy IP quality check commands and encrypted BYOK
//! API key status/configuration (`VaultId::ip_reputation`).
//!
//! All reputation requests are strictly opt-in, routed exclusively through the
//! chosen exit (zero fallback to direct host internet), and never expose raw
//! API keys to the UI.

use std::os::unix::fs::DirBuilderExt as _;
use std::path::{Path, PathBuf};

use crate::AppHandle;
use anclav_app::{
    IpReputationKeys, IpReputationKeysStatus, IpReputationProvider, load_reputation_keys,
    reputation_keys_status, resolve_profile_ip_quality_route, resolve_saved_proxy_ip_quality_route,
    set_reputation_key,
};
use anclav_domain::ProfileId;
use anclav_reach::{
    GeoConsistency, IpQualityError, IpQualityFlags, IpQualityReport, IpQualityVerdict, NetworkType,
    ProviderId, ProviderObservation, ProviderStatus, ReputationApiKeys, check_ip_quality,
};
use rand::Rng as _;
use serde::Serialize;

use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;
use crate::proxy_views::parse_proxy_id;

/// Safe boolean presence summary of optional BYOK API keys kept in `vault.enc`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IpQualityKeysStatusView {
    pub ipqs: bool,
    pub ipdata: bool,
    pub abuseipdb: bool,
}

impl From<IpReputationKeysStatus> for IpQualityKeysStatusView {
    fn from(s: IpReputationKeysStatus) -> Self {
        Self {
            ipqs: s.ipqs,
            ipdata: s.ipdata,
            abuseipdb: s.abuseipdb,
        }
    }
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "independent IP risk flags serialized to UI"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IpQualityFlagsView {
    pub datacenter: bool,
    pub vpn: bool,
    pub proxy: bool,
    pub tor: bool,
    pub abuser: bool,
    pub mobile: bool,
}

impl From<&IpQualityFlags> for IpQualityFlagsView {
    fn from(f: &IpQualityFlags) -> Self {
        Self {
            datacenter: f.datacenter,
            vpn: f.vpn,
            proxy: f.proxy,
            tor: f.tor,
            abuser: f.abuser,
            mobile: f.mobile,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GeoConsistencyView {
    pub countries: Vec<String>,
    pub timezones: Vec<String>,
    pub country_mismatch: bool,
    pub timezone_mismatch: bool,
}

impl From<&GeoConsistency> for GeoConsistencyView {
    fn from(g: &GeoConsistency) -> Self {
        Self {
            countries: g.countries.clone(),
            timezones: g.timezones.clone(),
            country_mismatch: g.country_mismatch,
            timezone_mismatch: g.timezone_mismatch,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderObservationView {
    pub provider: &'static str,
    pub status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ip: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asn: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub org: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub network_type: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub risk_score: Option<u8>,
    pub flags: IpQualityFlagsView,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IpQualityReportView {
    pub ip: String,
    /// `cleanIsp`, `datacenter`, or `highRisk`.
    pub verdict: &'static str,
    /// `isp`, `datacenter`, `mobile`, `tor`, or `unknown`.
    pub network_type: &'static str,
    pub risk_score: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asn: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub org: Option<String>,
    pub flags: IpQualityFlagsView,
    pub consistency: GeoConsistencyView,
    pub providers: Vec<ProviderObservationView>,
}

const fn verdict_code(v: IpQualityVerdict) -> &'static str {
    match v {
        IpQualityVerdict::CleanIsp => "cleanIsp",
        IpQualityVerdict::Datacenter => "datacenter",
        IpQualityVerdict::HighRisk => "highRisk",
    }
}

const fn network_type_code(nt: NetworkType) -> &'static str {
    match nt {
        NetworkType::Isp => "isp",
        NetworkType::Datacenter => "datacenter",
        NetworkType::Mobile => "mobile",
        NetworkType::Tor => "tor",
        NetworkType::Unknown => "unknown",
    }
}

const fn provider_code(p: ProviderId) -> &'static str {
    match p {
        ProviderId::IpApiIs => "ipapiIs",
        ProviderId::ProxyCheck => "proxycheck",
        ProviderId::IpInfo => "ipinfo",
        ProviderId::IpWhoIs => "ipwhoIs",
        ProviderId::Ipqs => "ipqs",
        ProviderId::IpData => "ipdata",
        ProviderId::AbuseIpDb => "abuseipdb",
    }
}

const fn status_code(s: ProviderStatus) -> &'static str {
    match s {
        ProviderStatus::Ok => "ok",
        ProviderStatus::RateLimited => "rateLimited",
        ProviderStatus::TimedOut => "timedOut",
        ProviderStatus::InvalidKey => "invalidKey",
        ProviderStatus::Unavailable => "error",
    }
}

fn obs_view(o: &ProviderObservation) -> ProviderObservationView {
    ProviderObservationView {
        provider: provider_code(o.id),
        status: status_code(o.status),
        ip: o.ip.clone(),
        country: o.country.clone(),
        timezone: o.timezone.clone(),
        asn: o.asn.clone(),
        org: o.org.clone(),
        network_type: (o.network_type != NetworkType::Unknown).then(|| network_type_code(o.network_type)),
        risk_score: o.risk_score,
        flags: IpQualityFlagsView::from(&o.flags),
        error: o.error.clone(),
    }
}

fn report_view(r: &IpQualityReport) -> IpQualityReportView {
    IpQualityReportView {
        ip: r.ip.clone(),
        verdict: verdict_code(r.verdict),
        network_type: network_type_code(r.network_type),
        risk_score: r.risk_score,
        country: r.country.clone(),
        timezone: r.timezone.clone(),
        asn: r.asn.clone(),
        org: r.org.clone(),
        flags: IpQualityFlagsView::from(&r.flags),
        consistency: GeoConsistencyView::from(&r.consistency),
        providers: r.providers.iter().map(obs_view).collect(),
    }
}

fn to_net_keys(keys: IpReputationKeys) -> ReputationApiKeys {
    ReputationApiKeys {
        ipqs: keys.ipqs,
        ipdata: keys.ipdata,
        abuseipdb: keys.abuseipdb,
    }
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

fn map_error(err: IpQualityError) -> CommandError {
    match err {
        IpQualityError::NoExit => CommandError::new(Code::NoExit),
        IpQualityError::ExitUnreachable { why, detail } => CommandError::new(Code::ExitDown)
            .with("why", why.code())
            .detail(detail),
        IpQualityError::AllProvidersFailed { detail } => CommandError::failed(detail),
    }
}

#[tauri::command]
pub async fn check_profile_ip_quality(app: AppHandle, id: String) -> CommandResult<IpQualityReportView> {
    off_main::run(app, move |_, shared| {
        shared.core.prepare_secrets();
        let pid = ProfileId::try_from(id.as_str()).map_err(|_| CommandError::new(Code::ProfileNotFound))?;
        let default_entry = shared.core.settings()?.default_entry;
        let ssh_sock = shared
            .core
            .layout
            .run(&pid)
            .join(anclav_vmm_protocol::ENTRY_SSH_SOCKET);
        let ssh_opt = ssh_sock.exists().then_some(ssh_sock.as_path());
        let (entry, exit) = resolve_profile_ip_quality_route(
            &pid,
            &default_entry,
            ssh_opt,
            &shared.core.servers,
            &shared.core.profiles,
            &shared.core.proxies,
            &*shared.core.vault,
        )?;
        let keys = to_net_keys(load_reputation_keys(&*shared.core.vault)?);
        let tor_dir = EphemeralTorDir::create()
            .map_err(|e| CommandError::failed(format!("create temporary Tor directory: {e}")))?;
        let report = check_ip_quality(&entry, &exit, tor_dir.path(), &keys).map_err(map_error)?;
        Ok(report_view(&report))
    })
    .await
}

#[tauri::command]
pub async fn check_saved_proxy_ip_quality(
    app: AppHandle,
    proxy_id: String,
) -> CommandResult<IpQualityReportView> {
    off_main::run(app, move |_, shared| {
        shared.core.prepare_secrets();
        let pid = parse_proxy_id(&proxy_id)?;
        let route = shared.core.check_route()?;
        let (entry, exit) = resolve_saved_proxy_ip_quality_route(
            &pid,
            &route,
            &shared.core.profiles,
            &shared.core.proxies,
            &*shared.core.vault,
        )?;
        let keys = to_net_keys(load_reputation_keys(&*shared.core.vault)?);
        let tor_dir = EphemeralTorDir::create()
            .map_err(|e| CommandError::failed(format!("create temporary Tor directory: {e}")))?;
        let report = check_ip_quality(&entry, &exit, tor_dir.path(), &keys).map_err(map_error)?;
        Ok(report_view(&report))
    })
    .await
}

#[tauri::command]
pub async fn ip_quality_keys_status(app: AppHandle) -> CommandResult<IpQualityKeysStatusView> {
    off_main::run(app, |_, shared| {
        shared.core.prepare_secrets();
        Ok(reputation_keys_status(&*shared.core.vault)?.into())
    })
    .await
}

#[tauri::command]
pub async fn set_ip_quality_key(
    app: AppHandle,
    provider: String,
    key: Option<String>,
) -> CommandResult<IpQualityKeysStatusView> {
    off_main::run(app, move |_, shared| {
        shared.core.prepare_secrets();
        let provider =
            IpReputationProvider::parse(&provider).ok_or_else(|| CommandError::new(Code::Internal))?;
        let status = set_reputation_key(&*shared.core.vault, provider, key.as_deref())?;
        Ok(status.into())
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;

    use super::EphemeralTorDir;

    #[test]
    fn ephemeral_tor_dir_is_unique_0700_and_removed_on_drop() {
        let a = EphemeralTorDir::create().unwrap();
        let b = EphemeralTorDir::create().unwrap();
        assert_ne!(a.path(), b.path());
        let mode = std::fs::metadata(a.path()).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
        let path = a.path().to_path_buf();
        drop(a);
        assert!(!path.exists());
    }
}
