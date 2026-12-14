//! Deterministic verdict, risk score, network type, and cross-provider geo/timezone
//! consistency aggregation across all responding reputation providers.

use std::collections::BTreeMap;

use super::{
    GeoConsistency, IpQualityFlags, IpQualityReport, IpQualityVerdict, NetworkType, ProviderObservation,
    ProviderStatus,
};

fn dedup_preserve(items: impl Iterator<Item = String>) -> Vec<String> {
    let mut out = Vec::new();
    for item in items {
        if !out.contains(&item) {
            out.push(item);
        }
    }
    out
}

fn majority_value(items: impl Iterator<Item = String>) -> Option<String> {
    let mut counts: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for (idx, item) in items.enumerate() {
        counts
            .entry(item)
            .and_modify(|(c, _)| *c += 1)
            .or_insert((1, idx));
    }
    counts
        .into_iter()
        .max_by(|a, b| a.1.0.cmp(&b.1.0).then_with(|| b.1.1.cmp(&a.1.1)))
        .map(|(k, _)| k)
}

/// Aggregates all provider observations into a single [`IpQualityReport`].
/// Caller guarantees `ip` was observed through the profile's exit and at least
/// one provider succeeded.
pub(crate) fn aggregate(ip: String, providers: Vec<ProviderObservation>, checked_at: u64) -> IpQualityReport {
    let ok: Vec<&ProviderObservation> = providers
        .iter()
        .filter(|p| p.status == ProviderStatus::Ok)
        .collect();

    let countries = dedup_preserve(ok.iter().filter_map(|p| p.country.clone()));
    let timezones = dedup_preserve(ok.iter().filter_map(|p| p.timezone.clone()));
    let asns = dedup_preserve(ok.iter().filter_map(|p| p.asn.clone()));

    let consistency = GeoConsistency {
        country_mismatch: countries.len() > 1,
        timezone_mismatch: timezones.len() > 1,
        countries,
        timezones,
        asns,
    };

    let country = majority_value(ok.iter().filter_map(|p| p.country.clone()));
    let timezone = majority_value(ok.iter().filter_map(|p| p.timezone.clone()));
    let asn = majority_value(ok.iter().filter_map(|p| p.asn.clone()));
    let org = ok.iter().find_map(|p| p.org.clone());

    let mut flags = IpQualityFlags::default();
    let mut saw_isp = false;
    for p in &ok {
        flags.datacenter |= p.flags.datacenter;
        flags.vpn |= p.flags.vpn;
        flags.proxy |= p.flags.proxy;
        flags.tor |= p.flags.tor;
        flags.abuser |= p.flags.abuser;
        flags.mobile |= p.flags.mobile;
        if p.network_type == NetworkType::Isp {
            saw_isp = true;
        }
    }

    let network_type = if flags.tor {
        NetworkType::Tor
    } else if flags.datacenter {
        NetworkType::Datacenter
    } else if flags.mobile {
        NetworkType::Mobile
    } else if saw_isp {
        NetworkType::Isp
    } else {
        NetworkType::Unknown
    };

    let risk_score = compute_risk_score(&ok, flags, &consistency);
    let verdict = if risk_score >= 65 || flags.abuser || flags.tor || flags.proxy || flags.vpn {
        IpQualityVerdict::HighRisk
    } else if flags.datacenter || risk_score >= 35 || consistency.country_mismatch {
        IpQualityVerdict::Datacenter
    } else {
        IpQualityVerdict::CleanIsp
    };

    IpQualityReport {
        ip,
        verdict,
        risk_score,
        network_type,
        country,
        timezone,
        asn,
        org,
        flags,
        consistency,
        providers,
        checked_at,
    }
}

fn compute_risk_score(
    ok: &[&ProviderObservation],
    flags: IpQualityFlags,
    consistency: &GeoConsistency,
) -> u8 {
    let scores: Vec<u16> = ok.iter().filter_map(|p| p.risk_score.map(u16::from)).collect();
    let mut score: u16 = if scores.is_empty() {
        0
    } else {
        let sum: u16 = scores.iter().copied().sum();
        let count = u16::try_from(scores.len()).unwrap_or(u16::MAX).max(1);
        let avg = sum / count;
        let peak = scores.iter().copied().max().unwrap_or(0);
        // Weight peak slightly so one strong abuser/fraud signal isn't diluted away.
        u16::midpoint(avg, peak)
    };

    if flags.tor || flags.abuser {
        score = score.max(80);
    } else if flags.proxy || flags.vpn {
        score = score.max(65);
    } else if flags.datacenter {
        score = score.max(45);
    }

    if consistency.country_mismatch {
        score = score.saturating_add(15);
    }
    if consistency.timezone_mismatch {
        score = score.saturating_add(8);
    }
    score.min(100) as u8
}
