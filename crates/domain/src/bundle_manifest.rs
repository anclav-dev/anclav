//! Manifest, mode, and option types for encrypted `.anclav` profile bundles.

use serde::{Deserialize, Serialize};

use crate::bundle::PortableProfile;
use crate::component::Component;
use crate::resources::Resources;
use crate::secrets::{ProfileSecrets, PublicExit, PublicProxy};

/// What machine disk or guest user data a `.anclav` bundle carries.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BundleDiskMode {
    /// Profile settings (and optional secrets) only — no disk or guest files.
    #[default]
    None,
    /// Full persistent VM disk image (`disk.raw`) — same CPU architecture only.
    FullDisk,
    /// Portable guest home data (`$HOME`: browser profile, files, configs) without the OS rootfs.
    /// Safe to transfer across operating systems and CPU architectures (`aarch64` ↔ `x86_64`).
    UserData,
}

/// Options controlling what is packed into a `.anclav` bundle on export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BundleExportOptions {
    /// Include saved credentials (exit/entry auth, API keys, secret variables, Profile Vault logins & 2FA codes).
    pub include_secrets: bool,
    /// Whether to include no disk data, the full persistent disk, or cross-OS portable user data.
    pub disk_mode: BundleDiskMode,
    /// Force a v1 disk stream for readers without sparse bundle support (`FullDisk` only).
    pub legacy_format: bool,
}

impl Default for BundleExportOptions {
    fn default() -> Self {
        Self {
            include_secrets: true,
            disk_mode: BundleDiskMode::None,
            legacy_format: false,
        }
    }
}

/// Pre-export summary for a profile shown in the export dialog.
#[expect(clippy::struct_excessive_bools, reason = "export capability flags")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleExportInfo {
    pub is_local: bool,
    pub encrypted: bool,
    pub disk_exists: bool,
    pub disk_allocated_bytes: u64,
    pub disk_logical_bytes: u64,
    pub disk_arch: String,
    pub user_data_available: bool,
    pub browser_running: bool,
    pub has_secrets: bool,
}

/// Summary returned after writing a `.anclav` bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleExportReport {
    pub manifest: BundleManifest,
    pub output_bytes: u64,
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "serde skip_serializing_if requires &T")]
const fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// Self-describing encrypted metadata stored as Entry 0 (`manifest.json`) for fast preview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BundleManifest {
    pub format_version: u16,
    pub exported_at_unix: u64,
    pub app_version: String,
    pub profile_name: String,
    pub resources: Resources,
    pub exit_kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_endpoint: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modules: Vec<String>,
    pub includes_secrets: bool,
    #[serde(default)]
    pub secret_count: usize,
    pub includes_disk: bool,
    #[serde(default)]
    pub disk_logical_bytes: u64,
    #[serde(default)]
    pub disk_allocated_bytes: u64,
    /// CPU architecture of `disk.raw` (`"aarch64"` or `"x86_64"`), when `includes_disk` is true.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disk_arch: Option<String>,
    /// Whether the bundle carries cross-OS portable `$HOME` user data (format v3).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub includes_user_data: bool,
    /// Uncompressed tar byte size of the portable user data entry.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub user_data_bytes: u64,
}

/// Counts portable credential items present in `secrets` (for manifest preview).
pub fn count_portable_secrets(secrets: &ProfileSecrets) -> usize {
    let mut n = usize::from(!secrets.exit.is_empty()) + usize::from(!secrets.entry.is_empty());
    n += secrets.providers.len() + secrets.endpoints.len() + secrets.variables.len() + secrets.vault.len();
    n
}

/// Describes a resolved `PublicExit` as `(kind, optional public endpoint)` without secrets.
pub fn exit_preview(exit: &PublicExit) -> (String, Option<String>) {
    let proxy_addr = |p: &PublicProxy| {
        if p.host.contains(':') {
            format!("[{}]:{}", p.host, p.port)
        } else {
            format!("{}:{}", p.host, p.port)
        }
    };
    match exit {
        PublicExit::None | PublicExit::Saved { .. } => ("none".to_owned(), None),
        PublicExit::System => ("system".to_owned(), None),
        PublicExit::Http(p) => ("http".to_owned(), Some(proxy_addr(p))),
        PublicExit::Socks5(p) => ("socks5".to_owned(), Some(proxy_addr(p))),
        PublicExit::WireGuard(w) => ("wireguard".to_owned(), Some(w.endpoint.to_string())),
        PublicExit::Tor(_) => ("tor".to_owned(), None),
        PublicExit::Ssh(s) => ("ssh".to_owned(), Some(s.endpoint_label())),
    }
}

/// Lists enabled optional modules for the manifest preview.
pub fn module_labels(profile: &PortableProfile) -> Vec<String> {
    let mut out = Vec::new();
    if profile.components.has(Component::Browser) {
        out.push("browser".to_owned());
    }
    if profile.persona_enabled {
        out.push("persona".to_owned());
    }
    if profile.vault_enabled {
        out.push("vault".to_owned());
    }
    out
}
