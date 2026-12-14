//! Privacy check findings as structured data for the page (`views.rs`).

use anclav_app::{Finding, HostValue, PrivacyReport};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckView {
    pub ok: bool,
    pub checks: usize,
    /// Seconds since the Unix epoch.
    pub at: u64,
    pub findings: Vec<FindingView>,
}

/// One place the host shows through, as data: the page words it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum FindingView {
    /// `what`: `name`, `user`, `home`, `cpu`, `maker`, `hypervisor`, `serial`,
    /// `dnsServer`, `gateway`, `mac`, `ip`.
    HostValue {
        what: &'static str,
        value: String,
    },
    HostDiskSize,
    HostFolder,
    CpuModel {
        seen: Option<String>,
        profile: String,
    },
    Midr {
        seen: Option<String>,
        profile: String,
    },
    CpuFeatures {
        model: String,
        seen: Option<String>,
    },
    Ipv6,
    Dmi {
        text: String,
    },
}

fn host_value(what: HostValue) -> &'static str {
    match what {
        HostValue::Name => "name",
        HostValue::User => "user",
        HostValue::Home => "home",
        HostValue::Cpu => "cpu",
        HostValue::Maker => "maker",
        HostValue::Hypervisor => "hypervisor",
        HostValue::Serial => "serial",
        HostValue::DnsServer => "dnsServer",
        HostValue::Gateway => "gateway",
        HostValue::Mac => "mac",
        HostValue::Ip => "ip",
    }
}

pub fn finding(f: &Finding) -> FindingView {
    match f.clone() {
        Finding::HostValue { what, value } => FindingView::HostValue {
            what: host_value(what),
            value,
        },
        Finding::HostDiskSize => FindingView::HostDiskSize,
        Finding::HostFolder => FindingView::HostFolder,
        Finding::CpuModel { seen, profile } => FindingView::CpuModel { seen, profile },
        Finding::Midr { seen, profile } => FindingView::Midr {
            seen,
            profile: format!("{profile:#x}"),
        },
        Finding::CpuFeatures { model, seen } => FindingView::CpuFeatures { model, seen },
        Finding::Ipv6 => FindingView::Ipv6,
        Finding::Dmi(text) => FindingView::Dmi { text },
    }
}

pub fn check(report: &PrivacyReport, at: u64) -> CheckView {
    CheckView {
        ok: report.ok(),
        checks: report.markers_checked,
        at,
        findings: report.findings.iter().map(finding).collect(),
    }
}
