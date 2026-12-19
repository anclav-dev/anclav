//! What a server's check found, as the page shows it (Settings → Servers).

use anclav_domain::ServerFacts;
use serde::Serialize;

const GIB: u64 = 1024 * 1024 * 1024;

#[expect(clippy::struct_excessive_bools, reason = "serialized UI view fields")]
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FactsView {
    pub os: String,
    pub machine: String,
    pub kernel: String,
    /// Trimmed kernel release string (`uname -r`), or `None` when absent.
    pub kernel_version: Option<String>,
    /// Whether this server supports custom ARM64 KVM `MIDR_EL1` identity (`Linux >= 6.15` on `arm64`).
    pub supports_cpu_identity: bool,
    /// usable, denied or missing.
    pub kvm: &'static str,
    pub free_gib: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disk_used_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disk_total_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disk_free_bytes: Option<u64>,
    pub systemd_user: bool,
    pub gocryptfs: bool,
    /// Swap is on there: a warning, not a problem.
    pub swap: bool,
    /// Swap is off, but its files were left to wipe (a swap-off cut short).
    pub swap_wipe: bool,
    /// The remote part's version in place there.
    pub part: Option<String>,
}

pub(super) fn facts(f: &ServerFacts) -> FactsView {
    FactsView {
        os: f.os.clone(),
        machine: f.machine.clone(),
        kernel: f.kernel.clone(),
        kernel_version: f.kernel_version(),
        supports_cpu_identity: f.supports_cpu_identity(),
        kvm: match f.kvm {
            anclav_domain::Kvm::Usable => "usable",
            anclav_domain::Kvm::Denied => "denied",
            anclav_domain::Kvm::Missing => "missing",
        },
        free_gib: f.free_bytes.map(|b| b / GIB),
        disk_used_bytes: f.used_bytes,
        disk_total_bytes: f.total_bytes,
        disk_free_bytes: f.free_bytes,
        systemd_user: f.systemd_user,
        gocryptfs: f.gocryptfs,
        swap: f.swap,
        swap_wipe: f.swap_wipe,
        part: f.part.as_ref().map(ToString::to_string),
    }
}
