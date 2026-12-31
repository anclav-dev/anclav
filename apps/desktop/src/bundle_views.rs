//! Serializable view structs and structured error mapping for `.anclav` desktop bundle commands.

use anclav_domain::{BundleDiskMode, BundleError, BundleImportOptions, BundleManifest};
use serde::Serialize;

use crate::error::{Code, CommandError};
use crate::views::ResourcesView;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BundlePathChoice {
    pub token: String,
    pub file_name: String,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "serialized UI export capability flags"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleExportInfoView {
    pub is_local: bool,
    pub encrypted: bool,
    pub disk_exists: bool,
    pub disk_allocated_bytes: u64,
    pub disk_logical_bytes: u64,
    pub max_disk_bytes: u64,
    pub disk_arch: String,
    pub user_data_available: bool,
    pub browser_running: bool,
    pub has_secrets: bool,
    pub suggested_file_name: String,
}

#[expect(clippy::struct_excessive_bools, reason = "serialized manifest preview flags")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleManifestView {
    pub format_version: u16,
    pub exported_at_unix: u64,
    pub app_version: String,
    pub profile_name: String,
    pub resources: ResourcesView,
    pub exit_kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_endpoint: Option<String>,
    pub modules: Vec<String>,
    pub includes_secrets: bool,
    pub secret_count: usize,
    pub includes_disk: bool,
    pub requires_disk_confirmation: bool,
    pub disk_logical_bytes: u64,
    pub disk_allocated_bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disk_arch: Option<String>,
    pub host_arch: String,
    pub includes_user_data: bool,
    pub user_data_bytes: u64,
}

impl From<BundleManifest> for BundleManifestView {
    fn from(m: BundleManifest) -> Self {
        Self {
            format_version: m.format_version,
            exported_at_unix: m.exported_at_unix,
            app_version: m.app_version,
            profile_name: m.profile_name,
            resources: m.resources.into(),
            exit_kind: m.exit_kind,
            exit_endpoint: m.exit_endpoint,
            modules: m.modules,
            includes_secrets: m.includes_secrets,
            secret_count: m.secret_count,
            includes_disk: m.includes_disk,
            requires_disk_confirmation: m.includes_disk
                && m.disk_logical_bytes > BundleImportOptions::DEFAULT_DISK_LIMIT,
            disk_logical_bytes: m.disk_logical_bytes,
            disk_allocated_bytes: m.disk_allocated_bytes,
            disk_arch: m.disk_arch,
            host_arch: std::env::consts::ARCH.to_owned(),
            includes_user_data: m.includes_user_data,
            user_data_bytes: m.user_data_bytes,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleExportResultView {
    pub manifest: BundleManifestView,
    pub output_bytes: u64,
    pub file_name: String,
    pub reveal_token: String,
}

/// Resolves the UI's `disk_mode` (or legacy `include_disk` boolean) into [`BundleDiskMode`].
pub(crate) fn parse_disk_mode(disk_mode: Option<&str>, include_disk: bool) -> Result<BundleDiskMode, CommandError> {
    match disk_mode {
        None => Ok(if include_disk {
            BundleDiskMode::FullDisk
        } else {
            BundleDiskMode::None
        }),
        Some("none") => Ok(BundleDiskMode::None),
        Some("full_disk" | "fullDisk") => Ok(BundleDiskMode::FullDisk),
        Some("user_data" | "userData") => Ok(BundleDiskMode::UserData),
        Some(_) => Err(CommandError::new(Code::Bundle).with("why", "invalidFormat")),
    }
}

/// Maps a [`BundleError`] to a structured [`CommandError`] for the UI.
pub(crate) fn command_error(err: &BundleError) -> CommandError {
    match err {
        BundleError::PassphraseTooShort { min } => CommandError::new(Code::Bundle)
            .with("why", "passphraseTooShort")
            .with("min", min),
        BundleError::PassphraseTooLong { max } => CommandError::new(Code::Bundle)
            .with("why", "passphraseTooLong")
            .with("max", max),
        BundleError::InvalidFormat => CommandError::new(Code::Bundle).with("why", "invalidFormat"),
        BundleError::UnsupportedVersion(v) => CommandError::new(Code::Bundle)
            .with("why", "unsupportedVersion")
            .with("version", v),
        BundleError::InvalidPassphraseOrCorrupt => {
            CommandError::new(Code::Bundle).with("why", "invalidPassphraseOrCorrupt")
        }
        BundleError::InsufficientDiskSpace => {
            CommandError::new(Code::Bundle).with("why", "insufficientDiskSpace")
        }
        BundleError::LargeDiskConfirmationRequired => {
            CommandError::new(Code::Bundle).with("why", "largeDiskConfirmationRequired")
        }
        BundleError::TooLarge => CommandError::new(Code::Bundle).with("why", "tooLarge"),
        BundleError::SymlinkRefused => CommandError::new(Code::Bundle).with("why", "symlinkRefused"),
        BundleError::ServerDiskUnsupported => {
            CommandError::new(Code::Bundle).with("why", "serverDiskUnsupported")
        }
        BundleError::EncryptedDiskUnsupported => {
            CommandError::new(Code::Bundle).with("why", "encryptedDiskUnsupported")
        }
        BundleError::DiskArchMismatch {
            source_arch,
            target_arch,
        } => CommandError::new(Code::Bundle)
            .with("why", "diskArchMismatch")
            .with("source", source_arch)
            .with("target", target_arch),
        BundleError::BrowserRunning => CommandError::new(Code::Bundle).with("why", "browserRunning"),
        BundleError::DiskNeedsRecovery => CommandError::new(Code::Bundle).with("why", "diskNeedsRecovery"),
        BundleError::StartMachineForUserData => {
            CommandError::new(Code::Bundle).with("why", "startMachineForUserData")
        }
        BundleError::NoUserData => CommandError::new(Code::Bundle).with("why", "noUserData"),
    }
}
