//! Installer state types, `SemVer` mode classification, and context assembly.

use std::cmp::Ordering;
use std::path::Path;

use semver::Version;
use serde::{Deserialize, Serialize};

use crate::paths;
use crate::payload::{self, PayloadMeta};
use crate::win32;

const EXTRACT_HEADROOM_BYTES: u64 = 16 * 1024 * 1024;
const FALLBACK_REQUIRED_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetupMode {
    Fresh,
    Upgrade,
    Reinstall,
    Downgrade,
    Uninstall,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PathCheck {
    pub normalized: String,
    pub drive: Option<String>,
    pub free_bytes: Option<u64>,
    pub required_bytes: u64,
    pub valid: bool,
    pub error_code: Option<String>,
    pub auto_appended: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupContext {
    pub app_version: String,
    pub mode: SetupMode,
    pub has_payload: bool,
    pub required_bytes: u64,
    pub default_dir: String,
    pub installed_version: Option<String>,
    pub installed_dir: Option<String>,
    pub autostart_enabled: bool,
    pub lang: String,
    pub path_check: PathCheck,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::struct_excessive_bools)]
pub struct InstallOptions {
    pub target_dir: String,
    pub start_menu: bool,
    pub desktop_shortcut: bool,
    pub add_to_path: bool,
    pub autostart: bool,
    pub launch_after: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallOptions {
    pub remove_data: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressEvent {
    pub stage: String,
    pub percent: u8,
    pub detail: String,
}

pub(crate) fn required_bytes_for(payload: Option<PayloadMeta>) -> u64 {
    payload.map_or(FALLBACK_REQUIRED_BYTES, |m| {
        m.uncompressed_len.saturating_add(EXTRACT_HEADROOM_BYTES)
    })
}

/// Classifies the installer mode from the bundled app version and any installed version.
pub fn classify_mode(app_ver: &str, installed_ver: Option<&str>, force_uninstall: bool) -> SetupMode {
    if force_uninstall {
        return SetupMode::Uninstall;
    }
    let Some(installed) = installed_ver.map(str::trim).filter(|s| !s.is_empty()) else {
        return SetupMode::Fresh;
    };
    let app_clean = app_ver.trim().trim_start_matches('v');
    let inst_clean = installed.trim_start_matches('v');
    match (Version::parse(app_clean), Version::parse(inst_clean)) {
        (Ok(app), Ok(inst)) => match app.cmp(&inst) {
            Ordering::Greater => SetupMode::Upgrade,
            Ordering::Equal => SetupMode::Reinstall,
            Ordering::Less => SetupMode::Downgrade,
        },
        _ if app_clean == inst_clean => SetupMode::Reinstall,
        _ => SetupMode::Upgrade,
    }
}

/// Builds the initial [`SetupContext`] by probing embedded payload, registry, and target path.
pub fn build_context(force_uninstall: bool, override_dir: Option<&Path>) -> SetupContext {
    let app_version = env!("CARGO_PKG_VERSION").to_owned();
    let payload_meta = payload::inspect_self_payload();
    let required_bytes = required_bytes_for(payload_meta);
    let installed = win32::read_installed_record();
    let installed_version = installed.as_ref().map(|r| r.version.clone());
    let mut installed_dir = installed.as_ref().map(|r| r.install_dir.clone());
    if force_uninstall
        && installed_dir.is_none()
        && let Ok(exe) = std::env::current_exe()
        && let Some(parent) = exe.parent()
        && anclav_win_host::validate_win_path_lexical(parent).is_ok()
        && anclav_win_host::check_path_and_ancestors_safe(parent).is_ok()
        && parent.join(crate::ops::MANIFEST_FILE).is_file()
    {
        installed_dir = Some(parent.to_string_lossy().into_owned());
    }
    let mode = classify_mode(&app_version, installed_version.as_deref(), force_uninstall);

    let default_dir = if let Some(dir) = override_dir {
        dir.to_string_lossy().into_owned()
    } else if let Some(dir) = installed_dir.as_ref().filter(|s| !s.trim().is_empty()) {
        dir.clone()
    } else {
        win32::default_install_dir().map_or_else(
            |_| r"C:\anclav".to_owned(),
            |p| p.to_string_lossy().into_owned(),
        )
    };

    let path_check =
        paths::inspect_install_path(&default_dir, installed_dir.as_deref(), required_bytes);

    SetupContext {
        app_version,
        mode,
        has_payload: payload_meta.is_some(),
        required_bytes,
        default_dir,
        installed_version,
        installed_dir,
        autostart_enabled: win32::query_autostart(),
        lang: win32::user_ui_lang().to_owned(),
        path_check,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_fresh_upgrade_reinstall_downgrade_and_uninstall() {
        assert_eq!(classify_mode("0.3.9", None, false), SetupMode::Fresh);
        assert_eq!(classify_mode("0.3.9", Some(""), false), SetupMode::Fresh);
        assert_eq!(classify_mode("0.3.10", Some("0.3.9"), false), SetupMode::Upgrade);
        assert_eq!(classify_mode("0.3.9", Some("v0.3.9"), false), SetupMode::Reinstall);
        assert_eq!(classify_mode("0.3.8", Some("0.3.9"), false), SetupMode::Downgrade);
        assert_eq!(classify_mode("0.3.9-rc.1", Some("0.3.9"), false), SetupMode::Downgrade);
        assert_eq!(classify_mode("0.3.9", Some("0.3.9-rc.1"), false), SetupMode::Upgrade);
        assert_eq!(classify_mode("0.3.10", Some("0.3.9"), true), SetupMode::Uninstall);
        assert_eq!(classify_mode("0.3.9", None, true), SetupMode::Uninstall);
    }
}
