//! Multi-provider exit IP quality & reputation check routed strictly through
//! the configured `Entry -> Exit` (SOCKS5, HTTP, WireGuard, Tor, or System).
//!
//! Zero fallback to direct host internet, zero HTML scraping, zero background
//! calls: runs strictly on explicit user request.

mod aggregate;
mod http;
mod providers;

use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use zeroize::Zeroizing;

use crate::entry::Entry;
use crate::exit::Exit;
use crate::why::Why;

use self::http::{FetchError, Transport};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IpQualityVerdict {
    CleanIsp,
    Datacenter,
    HighRisk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkType {
    Isp,
    Datacenter,
    Mobile,
    Tor,
    Unknown,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "independent IP risk flags from reputation providers"
)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IpQualityFlags {
    pub datacenter: bool,
    pub vpn: bool,
    pub proxy: bool,
    pub tor: bool,
    pub abuser: bool,
    pub mobile: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderId {
    IpApiIs,
    ProxyCheck,
    IpInfo,
    IpWhoIs,
    Ipqs,
    IpData,
    AbuseIpDb,
}

impl ProviderId {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::IpApiIs => "ipapi_is",
            Self::ProxyCheck => "proxycheck",
            Self::IpInfo => "ipinfo",
            Self::IpWhoIs => "ipwhois",
            Self::Ipqs => "ipqs",
            Self::IpData => "ipdata",
            Self::AbuseIpDb => "abuseipdb",
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::IpApiIs => "ipapi.is",
            Self::ProxyCheck => "proxycheck.io",
            Self::IpInfo => "ipinfo.io",
            Self::IpWhoIs => "ipwho.is",
            Self::Ipqs => "IPQualityScore",
            Self::IpData => "ipdata.co",
            Self::AbuseIpDb => "AbuseIPDB",
        }
    }

    pub const fn is_byok(self) -> bool {
        matches!(self, Self::Ipqs | Self::IpData | Self::AbuseIpDb)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderStatus {
    Ok,
    Unavailable,
    RateLimited,
    InvalidKey,
    TimedOut,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderObservation {
    pub id: ProviderId,
    pub name: String,
    pub byok: bool,
    pub status: ProviderStatus,
    pub ip: Option<String>,
    pub country: Option<String>,
    pub timezone: Option<String>,
    pub asn: Option<String>,
    pub org: Option<String>,
    pub network_type: NetworkType,
    pub risk_score: Option<u8>,
    pub flags: IpQualityFlags,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoConsistency {
    pub countries: Vec<String>,
    pub timezones: Vec<String>,
    pub asns: Vec<String>,
    pub country_mismatch: bool,
    pub timezone_mismatch: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IpQualityReport {
    pub ip: String,
    pub verdict: IpQualityVerdict,
    pub risk_score: u8,
    pub network_type: NetworkType,
    pub country: Option<String>,
    pub timezone: Option<String>,
    pub asn: Option<String>,
    pub org: Option<String>,
    pub flags: IpQualityFlags,
    pub consistency: GeoConsistency,
    pub providers: Vec<ProviderObservation>,
    pub checked_at: u64,
}

/// Optional user-supplied API keys loaded from encrypted `vault.enc` (zeroized on drop).
#[derive(Clone, Default, PartialEq, Eq)]
pub struct ReputationApiKeys {
    pub ipqs: Option<Zeroizing<String>>,
    pub ipdata: Option<Zeroizing<String>>,
    pub abuseipdb: Option<Zeroizing<String>>,
}

impl fmt::Debug for ReputationApiKeys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReputationApiKeys")
            .field("ipqs", &self.ipqs.as_ref().map(|_| "***"))
            .field("ipdata", &self.ipdata.as_ref().map(|_| "***"))
            .field("abuseipdb", &self.abuseipdb.as_ref().map(|_| "***"))
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum IpQualityError {
    #[error("profile has no network exit configured")]
    NoExit,
    #[error("exit is unreachable ({why:?}): {detail}")]
    ExitUnreachable { why: Why, detail: String },
    #[error("all IP reputation providers failed: {detail}")]
    AllProvidersFailed { detail: String },
}

fn failed_obs(id: ProviderId, err: &FetchError) -> ProviderObservation {
    let (status, msg) = match err {
        FetchError::TimedOut => (ProviderStatus::TimedOut, "timed out".to_owned()),
        FetchError::RateLimited => (ProviderStatus::RateLimited, "rate limited (HTTP 429)".to_owned()),
        FetchError::InvalidKey => (ProviderStatus::InvalidKey, "API key rejected".to_owned()),
        FetchError::Provider(m) => (ProviderStatus::Unavailable, m.clone()),
        FetchError::Exit { detail, .. } => (ProviderStatus::Unavailable, detail.clone()),
    };
    ProviderObservation {
        id,
        name: id.display_name().to_owned(),
        byok: id.is_byok(),
        status,
        ip: None,
        country: None,
        timezone: None,
        asn: None,
        org: None,
        network_type: NetworkType::Unknown,
        risk_score: None,
        flags: IpQualityFlags::default(),
        error: Some(msg),
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Validates a user-supplied BYOK API key before interpolating it into a URL
/// path, query parameter, or HTTP header.
pub(crate) fn validate_api_key(key: &str) -> Result<&str, FetchError> {
    if key.is_empty()
        || key.len() > 256
        || key
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '/' | '?' | '#' | '&' | '%'))
    {
        return Err(FetchError::InvalidKey);
    }
    Ok(key)
}

async fn query_phase2(
    transport: &Transport,
    ip: &str,
    keys: &ReputationApiKeys,
    observations: &mut Vec<ProviderObservation>,
) {
    let Some(ip) = providers::clean_ip_str(ip) else {
        return;
    };
    let ip = ip.as_str();
    let proxycheck_path = format!("/v2/{ip}?vpn=1&asn=1&risk=1");
    let ipqs_req = keys.ipqs.as_deref().map(|k| {
        validate_api_key(k.as_str()).map(|k| Zeroizing::new(format!("/api/json/ip/{k}/{ip}?strictness=1")))
    });
    let ipdata_req = keys
        .ipdata
        .as_deref()
        .map(|k| validate_api_key(k.as_str()).map(|k| Zeroizing::new(format!("/{ip}?api-key={k}"))));
    let abuse_req = keys.abuseipdb.as_deref().map(|k| validate_api_key(k.as_str()));
    let abuse_path = format!("/api/v2/check?ipAddress={ip}&maxAgeInDays=90");

    let (r_pc, r_ipqs, r_ipdata, r_abuse) = tokio::join!(
        transport.get_json("proxycheck.io", &proxycheck_path, &[]),
        async {
            match ipqs_req.as_ref() {
                Some(Ok(path)) => Some(transport.get_json("ipqualityscore.com", path.as_str(), &[]).await),
                Some(Err(_)) => Some(Err(FetchError::InvalidKey)),
                None => None,
            }
        },
        async {
            match ipdata_req.as_ref() {
                Some(Ok(path)) => Some(transport.get_json("api.ipdata.co", path.as_str(), &[]).await),
                Some(Err(_)) => Some(Err(FetchError::InvalidKey)),
                None => None,
            }
        },
        async {
            match abuse_req {
                Some(Ok(key)) => Some(
                    transport
                        .get_json("api.abuseipdb.com", &abuse_path, &[("Key", key)])
                        .await,
                ),
                Some(Err(_)) => Some(Err(FetchError::InvalidKey)),
                None => None,
            }
        },
    );

    observations.push(match r_pc {
        Ok(val) => providers::parse_proxycheck(ip, &val),
        Err(err) => failed_obs(ProviderId::ProxyCheck, &err),
    });
    if let Some(res) = r_ipqs {
        observations.push(match res {
            Ok(val) => providers::parse_ipqs(ip, &val),
            Err(err) => failed_obs(ProviderId::Ipqs, &err),
        });
    }
    if let Some(res) = r_ipdata {
        observations.push(match res {
            Ok(val) => providers::parse_ipdata(ip, &val),
            Err(err) => failed_obs(ProviderId::IpData, &err),
        });
    }
    if let Some(res) = r_abuse {
        observations.push(match res {
            Ok(val) => providers::parse_abuseipdb(ip, &val),
            Err(err) => failed_obs(ProviderId::AbuseIpDb, &err),
        });
    }
}

/// Checks exit IP quality strictly through `entry -> exit` without starting any VM.
pub async fn check_ip_quality(
    entry: &Entry,
    exit: &Exit,
    keys: &ReputationApiKeys,
) -> Result<IpQualityReport, IpQualityError> {
    if matches!(exit, Exit::None) {
        return Err(IpQualityError::NoExit);
    }
    let transport = Transport::open(entry, exit).await.map_err(|(why, detail)| {
        if why == Why::NoExit {
            IpQualityError::NoExit
        } else {
            IpQualityError::ExitUnreachable { why, detail }
        }
    })?;

    // Phase 1: concurrent self-IP discovery + reputation via free JSON providers.
    let (r_ipapi, r_ipinfo, r_ipwho) = tokio::join!(
        transport.get_json("api.ipapi.is", "/", &[]),
        transport.get_json("ipinfo.io", "/json", &[]),
        transport.get_json("ipwho.is", "/", &[]),
    );

    let mut observations = Vec::with_capacity(7);
    let mut exit_err: Option<(Why, String)> = None;

    for (id, res, parse) in [
        (
            ProviderId::IpApiIs,
            r_ipapi,
            providers::parse_ipapi_is as fn(&serde_json::Value) -> ProviderObservation,
        ),
        (ProviderId::IpInfo, r_ipinfo, providers::parse_ipinfo),
        (ProviderId::IpWhoIs, r_ipwho, providers::parse_ipwho_is),
    ] {
        match res {
            Ok(val) => observations.push(parse(&val)),
            Err(err) => {
                if let FetchError::Exit { why, detail } = &err
                    && exit_err.is_none()
                {
                    exit_err = Some((why.clone(), detail.clone()));
                }
                observations.push(failed_obs(id, &err));
            }
        }
    }

    let ip = observations
        .iter()
        .filter(|o| o.status == ProviderStatus::Ok)
        .find_map(|o| o.ip.as_deref().and_then(providers::clean_ip_str));

    let Some(ip) = ip else {
        if let Some((why, detail)) = exit_err {
            return Err(IpQualityError::ExitUnreachable { why, detail });
        }
        let detail = observations
            .iter()
            .filter_map(|o| o.error.as_deref())
            .collect::<Vec<_>>()
            .join("; ");
        return Err(IpQualityError::AllProvidersFailed { detail });
    };

    // Phase 2: IP-parameterized free provider (`proxycheck.io`) + optional BYOK
    // providers, all strictly routed through the exact same exit transport.
    Box::pin(query_phase2(&transport, &ip, keys, &mut observations)).await;

    Ok(aggregate::aggregate(ip, observations, unix_now()))
}

#[cfg(test)]
mod tests;
