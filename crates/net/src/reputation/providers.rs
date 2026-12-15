//! Pure JSON parsers for free and BYOK IP reputation providers.
//! No HTML scraping; strictly structured JSON APIs.

use serde_json::Value;

use super::{IpQualityFlags, NetworkType, ProviderId, ProviderObservation, ProviderStatus};

fn clean_str(v: Option<&Value>) -> Option<String> {
    let s = v?.as_str()?.trim();
    if s.is_empty() || s.len() > 256 || s.bytes().any(|b| b.is_ascii_control()) {
        return None;
    }
    Some(s.to_owned())
}

pub(crate) fn clean_ip_str(s: &str) -> Option<String> {
    s.trim().parse::<std::net::IpAddr>().ok().map(|ip| ip.to_string())
}

fn clean_ip(v: Option<&Value>) -> Option<String> {
    clean_ip_str(v?.as_str()?)
}

fn clean_country(v: Option<&Value>) -> Option<String> {
    let s = clean_str(v)?.to_ascii_uppercase();
    if s.len() == 2 && s.bytes().all(|b| b.is_ascii_uppercase()) && s != "XX" {
        Some(s)
    } else {
        None
    }
}

fn clean_asn(v: Option<&Value>) -> Option<String> {
    let raw = match v? {
        Value::String(s) => s.trim().to_owned(),
        Value::Number(n) => format!("AS{n}"),
        _ => return None,
    };
    let upper = raw.to_ascii_uppercase();
    let digits = upper
        .strip_prefix("AS")
        .unwrap_or(&upper)
        .split_whitespace()
        .next()?;
    if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
        Some(format!("AS{digits}"))
    } else {
        None
    }
}

fn bool_at(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn u8_clamped(v: Option<&Value>) -> Option<u8> {
    let n: u64 = match v? {
        Value::Number(num) => num.as_u64().or_else(|| {
            let f = num.as_f64()?;
            if !f.is_finite() || f <= 0.0 {
                return Some(0);
            }
            if f >= 100.0 {
                return Some(100);
            }
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "bounded to 0.0..=100.0 above"
            )]
            Some(f.round() as u64)
        })?,
        Value::String(s) => s.trim().parse::<u64>().ok()?,
        _ => return None,
    };
    u8::try_from(n.min(100)).ok()
}

fn base_obs(id: ProviderId) -> ProviderObservation {
    ProviderObservation {
        id,
        name: id.display_name().to_owned(),
        byok: id.is_byok(),
        status: ProviderStatus::Ok,
        ip: None,
        country: None,
        timezone: None,
        asn: None,
        org: None,
        network_type: NetworkType::Unknown,
        risk_score: None,
        flags: IpQualityFlags::default(),
        error: None,
    }
}

fn classify_type_label(raw: &str) -> NetworkType {
    match raw.to_ascii_lowercase().as_str() {
        "isp" | "residential" | "fixed" => NetworkType::Isp,
        "hosting" | "datacenter" | "business" | "education" | "government" => NetworkType::Datacenter,
        "mobile" | "cellular" => NetworkType::Mobile,
        "tor" => NetworkType::Tor,
        _ => NetworkType::Unknown,
    }
}

/// Parses `https://api.ipapi.is/`.
pub(crate) fn parse_ipapi_is(val: &Value) -> ProviderObservation {
    let mut obs = base_obs(ProviderId::IpApiIs);
    if let Some(err) = clean_str(val.get("error")) {
        obs.status = if err.to_ascii_lowercase().contains("limit") {
            ProviderStatus::RateLimited
        } else {
            ProviderStatus::Unavailable
        };
        obs.error = Some(err);
        return obs;
    }
    obs.ip = clean_ip(val.get("ip"));
    obs.country = clean_country(val.pointer("/location/country_code"))
        .or_else(|| clean_country(val.get("country_code")));
    obs.timezone = clean_str(val.pointer("/location/timezone")).or_else(|| clean_str(val.get("timezone")));
    let flat_asn = clean_str(val.get("asn"));
    let (flat_asn_num, flat_asn_org) = match flat_asn.as_deref() {
        Some(s) => match s.split_once(' ') {
            Some((a, o)) => (Some(a.to_owned()), Some(o.trim().to_owned())),
            None => (Some(s.to_owned()), None),
        },
        None => (None, None),
    };
    obs.asn = clean_asn(val.pointer("/asn/asn")).or_else(|| {
        flat_asn_num
            .as_deref()
            .and_then(|s| clean_asn(Some(&Value::String(s.to_owned()))))
    });
    obs.org = clean_str(val.pointer("/asn/org"))
        .or_else(|| clean_str(val.pointer("/company/name")))
        .or_else(|| clean_str(val.get("company")))
        .or(flat_asn_org);
    obs.flags = IpQualityFlags {
        datacenter: bool_at(val, "is_datacenter"),
        vpn: bool_at(val, "is_vpn"),
        proxy: bool_at(val, "is_proxy"),
        tor: bool_at(val, "is_tor"),
        abuser: bool_at(val, "is_abuser"),
        mobile: bool_at(val, "is_mobile"),
    };
    let asn_type = clean_str(val.pointer("/asn/type"))
        .or_else(|| clean_str(val.pointer("/company/type")))
        .unwrap_or_default();
    obs.network_type = if obs.flags.tor {
        NetworkType::Tor
    } else if obs.flags.datacenter {
        NetworkType::Datacenter
    } else if obs.flags.mobile {
        NetworkType::Mobile
    } else {
        classify_type_label(&asn_type)
    };
    if obs.ip.is_none() {
        obs.status = ProviderStatus::Unavailable;
        obs.error = Some("missing ip field".into());
    }
    obs
}

/// Parses `https://proxycheck.io/v2/<ip>?vpn=1&asn=1&risk=1`.
pub(crate) fn parse_proxycheck(ip: &str, val: &Value) -> ProviderObservation {
    let mut obs = base_obs(ProviderId::ProxyCheck);
    let status = clean_str(val.get("status")).unwrap_or_default();
    if status.eq_ignore_ascii_case("denied") || status.eq_ignore_ascii_case("error") {
        let msg = clean_str(val.get("message")).unwrap_or_else(|| status.clone());
        obs.status =
            if msg.to_ascii_lowercase().contains("limit") || msg.to_ascii_lowercase().contains("exhausted") {
                ProviderStatus::RateLimited
            } else {
                ProviderStatus::Unavailable
            };
        obs.error = Some(msg);
        return obs;
    }
    let Some(entry) = val.get(ip) else {
        obs.status = ProviderStatus::Unavailable;
        obs.error = Some("missing IP record".into());
        return obs;
    };
    obs.ip = Some(ip.to_owned());
    obs.country = clean_country(entry.get("isocode"));
    obs.timezone = clean_str(entry.get("timezone"));
    obs.asn = clean_asn(entry.get("asn"));
    obs.org = clean_str(entry.get("provider")).or_else(|| clean_str(entry.get("organisation")));
    obs.risk_score = u8_clamped(entry.get("risk"));
    let proxy_yes = clean_str(entry.get("proxy")).is_some_and(|s| s.eq_ignore_ascii_case("yes"));
    let kind = clean_str(entry.get("type"))
        .unwrap_or_default()
        .to_ascii_lowercase();
    obs.flags.vpn = kind.contains("vpn");
    obs.flags.tor = kind.contains("tor");
    obs.flags.datacenter = kind.contains("hosting")
        || kind.contains("datacenter")
        || kind.contains("business")
        || kind.contains("commercial");
    obs.flags.proxy = proxy_yes && !obs.flags.vpn && !obs.flags.tor;
    if kind.contains("residential") || kind.contains("isp") {
        obs.network_type = NetworkType::Isp;
    } else if kind.contains("wireless") || kind.contains("mobile") {
        obs.flags.mobile = true;
        obs.network_type = NetworkType::Mobile;
    } else if obs.flags.tor {
        obs.network_type = NetworkType::Tor;
    } else if obs.flags.datacenter {
        obs.network_type = NetworkType::Datacenter;
    }
    obs
}

/// Parses `https://ipinfo.io/json`.
pub(crate) fn parse_ipinfo(val: &Value) -> ProviderObservation {
    let mut obs = base_obs(ProviderId::IpInfo);
    if let Some(err) = clean_str(val.pointer("/error/message")).or_else(|| clean_str(val.get("error"))) {
        obs.status = ProviderStatus::Unavailable;
        obs.error = Some(err);
        return obs;
    }
    obs.ip = clean_ip(val.get("ip"));
    obs.country = clean_country(val.get("country"));
    obs.timezone = clean_str(val.get("timezone"));
    if let Some(org_line) = clean_str(val.get("org")) {
        if let Some((asn_part, rest)) = org_line.split_once(' ') {
            obs.asn = clean_asn(Some(&Value::String(asn_part.to_owned())));
            obs.org = Some(rest.trim().to_owned()).filter(|s| !s.is_empty());
        } else {
            obs.org = Some(org_line);
        }
    }
    if obs.ip.is_none() {
        obs.status = ProviderStatus::Unavailable;
        obs.error = Some("missing ip field".into());
    }
    obs
}

/// Parses `https://ipwho.is/`.
pub(crate) fn parse_ipwho_is(val: &Value) -> ProviderObservation {
    let mut obs = base_obs(ProviderId::IpWhoIs);
    if val.get("success").and_then(Value::as_bool) == Some(false) {
        let msg = clean_str(val.get("message")).unwrap_or_else(|| "request failed".into());
        obs.status = if msg.to_ascii_lowercase().contains("limit") {
            ProviderStatus::RateLimited
        } else {
            ProviderStatus::Unavailable
        };
        obs.error = Some(msg);
        return obs;
    }
    obs.ip = clean_ip(val.get("ip"));
    obs.country = clean_country(val.get("country_code"));
    obs.timezone = clean_str(val.pointer("/timezone/id"));
    obs.asn = clean_asn(val.pointer("/connection/asn"));
    obs.org = clean_str(val.pointer("/connection/isp")).or_else(|| clean_str(val.pointer("/connection/org")));
    if obs.ip.is_none() {
        obs.status = ProviderStatus::Unavailable;
        obs.error = Some("missing ip field".into());
    }
    obs
}

/// Parses BYOK `https://ipqualityscore.com/api/json/ip/<key>/<ip>?strictness=1`.
pub(crate) fn parse_ipqs(ip: &str, val: &Value) -> ProviderObservation {
    let mut obs = base_obs(ProviderId::Ipqs);
    if val.get("success").and_then(Value::as_bool) == Some(false) {
        let msg = clean_str(val.get("message")).unwrap_or_else(|| "request failed".into());
        let lower = msg.to_ascii_lowercase();
        obs.status = if lower.contains("invalid") && lower.contains("key") {
            ProviderStatus::InvalidKey
        } else if lower.contains("limit") || lower.contains("exceeded") {
            ProviderStatus::RateLimited
        } else {
            ProviderStatus::Unavailable
        };
        obs.error = Some(msg);
        return obs;
    }
    obs.ip = Some(ip.to_owned());
    obs.country = clean_country(val.get("country_code"));
    obs.timezone = clean_str(val.get("timezone"));
    obs.asn = clean_asn(val.get("ASN"));
    obs.org = clean_str(val.get("ISP")).or_else(|| clean_str(val.get("organization")));
    obs.risk_score = u8_clamped(val.get("fraud_score"));
    obs.flags = IpQualityFlags {
        datacenter: bool_at(val, "is_crawler")
            || clean_str(val.get("connection_type")).is_some_and(|c| c.eq_ignore_ascii_case("Data Center")),
        vpn: bool_at(val, "vpn") || bool_at(val, "active_vpn"),
        proxy: bool_at(val, "proxy"),
        tor: bool_at(val, "tor") || bool_at(val, "active_tor"),
        abuser: bool_at(val, "recent_abuse") || bool_at(val, "bot_status"),
        mobile: bool_at(val, "mobile"),
    };
    let conn = clean_str(val.get("connection_type")).unwrap_or_default();
    obs.network_type = if obs.flags.tor {
        NetworkType::Tor
    } else if obs.flags.mobile {
        NetworkType::Mobile
    } else if obs.flags.datacenter {
        NetworkType::Datacenter
    } else if conn.eq_ignore_ascii_case("Residential") {
        NetworkType::Isp
    } else {
        NetworkType::Unknown
    };
    obs
}

/// Parses BYOK `https://api.ipdata.co/<ip>?api-key=<key>`.
pub(crate) fn parse_ipdata(ip: &str, val: &Value) -> ProviderObservation {
    let mut obs = base_obs(ProviderId::IpData);
    if let Some(msg) = clean_str(val.get("message")) {
        obs.status = ProviderStatus::Unavailable;
        obs.error = Some(msg);
        return obs;
    }
    obs.ip = clean_ip(val.get("ip")).or_else(|| Some(ip.to_owned()));
    obs.country = clean_country(val.get("country_code"));
    obs.timezone = clean_str(val.pointer("/time_zone/name"));
    obs.asn = clean_asn(val.pointer("/asn/asn"));
    obs.org = clean_str(val.pointer("/asn/name"));
    let threat = val.get("threat").unwrap_or(&Value::Null);
    obs.flags = IpQualityFlags {
        datacenter: bool_at(threat, "is_datacenter"),
        vpn: false,
        proxy: bool_at(threat, "is_proxy") || bool_at(threat, "is_anonymous"),
        tor: bool_at(threat, "is_tor"),
        abuser: bool_at(threat, "is_known_abuser")
            || bool_at(threat, "is_known_attacker")
            || bool_at(threat, "is_threat"),
        mobile: val.get("carrier").is_some_and(Value::is_object),
    };
    let asn_type = clean_str(val.pointer("/asn/type")).unwrap_or_default();
    obs.network_type = if obs.flags.tor {
        NetworkType::Tor
    } else if obs.flags.datacenter {
        NetworkType::Datacenter
    } else if obs.flags.mobile {
        NetworkType::Mobile
    } else {
        classify_type_label(&asn_type)
    };
    obs
}

/// Parses BYOK `https://api.abuseipdb.com/api/v2/check?ipAddress=<ip>&maxAgeInDays=90`.
pub(crate) fn parse_abuseipdb(ip: &str, val: &Value) -> ProviderObservation {
    let mut obs = base_obs(ProviderId::AbuseIpDb);
    if let Some(errs) = val.get("errors").and_then(Value::as_array)
        && !errs.is_empty()
    {
        let msg = clean_str(errs[0].get("detail")).unwrap_or_else(|| "API error".into());
        obs.status = ProviderStatus::Unavailable;
        obs.error = Some(msg);
        return obs;
    }
    let Some(data) = val.get("data") else {
        obs.status = ProviderStatus::Unavailable;
        obs.error = Some("missing data field".into());
        return obs;
    };
    obs.ip = clean_ip(data.get("ipAddress")).or_else(|| Some(ip.to_owned()));
    obs.country = clean_country(data.get("countryCode"));
    obs.org = clean_str(data.get("isp"));
    obs.risk_score = u8_clamped(data.get("abuseConfidenceScore"));
    obs.flags.tor = bool_at(data, "isTor");
    obs.flags.abuser = obs.risk_score.is_some_and(|s| s >= 25);
    let usage = clean_str(data.get("usageType"))
        .unwrap_or_default()
        .to_ascii_lowercase();
    if usage.contains("data center") || usage.contains("web hosting") || usage.contains("transit") {
        obs.flags.datacenter = true;
        obs.network_type = NetworkType::Datacenter;
    } else if usage.contains("mobile") {
        obs.flags.mobile = true;
        obs.network_type = NetworkType::Mobile;
    } else if usage.contains("fixed line isp") || usage.contains("isp") {
        obs.network_type = NetworkType::Isp;
    }
    obs
}
