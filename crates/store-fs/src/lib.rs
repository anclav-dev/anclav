//! Local storage under one data directory (`ANCLAV_HOME`):
//!
//! ```text
//! images/<id>/      rootfs.raw vmlinuz initrd.img manifest.json   (+ images/current)
//! profiles/<id>/    profile.json state.json disk.raw id_ed25519[.pub]
//! run/<short>/      run directory of a running machine
//! settings.json     the person's settings
//! ```
//!
//! The profiles' secrets are not here: they are in the chosen secret store ([`Vault`]:
//! the Keychain, 1Password or Bitwarden).
//! `images/`, `run/` and the disks are kept out of backups ([`exclude_from_backups`]).

// A build for people must never honour the test-only switches.
#[cfg(all(feature = "test-hooks", not(anclav_test_build)))]
compile_error!("the test-hooks feature is for `cargo xtask vm-test` only");

mod backup;
mod bitwarden;
pub mod browser_override;
mod bundle;
mod bundle_crypto;
mod bundle_stream;
#[cfg(test)]
mod claims_tests;
mod cli_launcher;
mod data_format;
pub mod diagnostics;
mod diff;
mod disk_names;
mod disks;
mod disks_clone;
mod disks_migrate;
mod events;
mod folders;
mod font_disks;
mod footprint;
mod harness_cache;
mod host_build_trust;
mod host_files;
mod host_provider_discover;
mod images;
mod iso;
mod json;
mod kept_items;
mod keyfile;
mod keys;
mod layout;
mod legacy;
#[cfg(not(target_os = "macos"))]
pub mod linux_keyring;
mod local_crypt;
#[cfg(any(not(target_os = "macos"), test))]
mod local_crypt_linux;
#[cfg(target_os = "macos")]
mod local_crypt_macos;
#[cfg(target_os = "macos")]
mod local_crypt_place;
mod local_vault;
mod locked;
#[cfg(test)]
mod manager_fakes;
mod manager_items;
mod manager_program;
#[cfg(test)]
mod manager_tests;
pub mod native_host;
mod once;
mod onepassword;
mod opened_store;
mod owned;
mod permissions;
mod profile_file;
mod profile_locks;
mod profiles;
mod proxies;
mod retired_ids;
mod rootfs;
mod scope;
mod server_autostart;
mod server_owner;
mod servers;
mod settings;
mod settings_file;
mod settings_idle;
mod snapshots;
mod ssh_discover;
mod staged_transfers;
mod staged_transfers_crypto;
mod start_source;
mod store_settings;
mod telemetry_settings;
mod templates;
mod terminal_settings;
mod user_dirs;
mod vault;
mod vault_choice;
#[cfg(test)]
mod vault_choice_tests;
mod vault_crypto;
mod vault_key_backend;
mod vault_migrate;
mod vault_recovery;
mod wsl_key_client;

pub use backup::exclude_data as exclude_from_backups;
pub use browser_override::{
    BrowserOverrideState, OVERRIDE_ISO_FILE, OVERRIDE_VOLUME_ID, disk_path as browser_override_disk,
    install_from_zip as install_browser_override, installed as installed_browser_override,
    remove as remove_browser_override, staging_zip_path as browser_override_staging_zip,
};
pub use bundle::FsBundles;
pub use cli_launcher::{AppImageRun, CliPlace, TemporaryCause, is_dead_cli, stable_cli};
pub use data_format::{DATA_FORMAT, DataFormatError, downgrade_data};
pub use diff::SystemDiff;
pub use disks::FsDisks;
pub use events::FsEvents;
pub use folders::{FOLDERS_FILE, FsFolderStore};
pub use font_disks::MAC_FONT_FOLDERS;
pub use footprint::{Footprint, FootprintError, NotOurs, remove_entry, remove_if_empty};
pub use harness_cache::{FsHarnessCache, HarnessCacheFsError};
pub use host_build_trust::{FsHostBuildTrustStore, HOST_BUILD_TRUST_FILE, HOST_BUILD_TRUST_LOCK_FILE};
pub use host_files::FsHostFiles;
#[cfg(feature = "fuzzing")]
pub use host_provider_discover::fuzz_host_config;
pub use host_provider_discover::{
    FsHostProviderDiscoverer, MAX_HOST_CONFIG_BYTES, discover_host_provider_configs,
};
pub use images::{FsImages, ImageInfo, ImageManifest, LocalImageInspect};
pub use json::write_text as write_private_text;
pub use kept_items::KeychainItem;
pub use keys::FsKeys;
pub use layout::{Layout, ProjectFolderError};
pub use legacy::{SecretsMoved, prepare_secrets, secrets_were_on_disk};
pub use local_crypt::HdiutilLocalCrypt;
pub use local_vault::{LocalVault, VAULT_FILE, VAULT_KEY_SERVICE};
pub use locked::hold_ssh_entries;
pub use manager_program::ProgramDirs;
pub use once::run_once;
pub use opened_store::Store;
pub use owned::{only_ours, only_ours_from_root};
pub use permissions::{
    FsPermissions, PERMISSIONS_FILE, PERMISSIONS_LOCK_FILE, PermissionsLock, PermissionsState,
};
pub use profiles::FsProfiles;
pub use proxies::{FsProxyStore, PROXY_SERVICE};
pub use server_autostart::{FsServerAutoStartStore, SERVER_AUTOSTART_FILE, SERVER_AUTOSTART_LOCK_FILE};
pub use server_owner::server_owner_secret;
pub use servers::{FsServers, SERVER_SERVICE};
pub use settings::{
    DEFAULT_LOG_FILE_MIB, DEFAULT_UI_SIZE, FsSettings, IdleSettings, ImageSource, Language, MAX_LOG_FILE_MIB,
    MIN_LOG_FILE_MIB, ParseLanguageError, Settings, SettingsUnreadable, ToolAskAlert, UI_SIZE_MAX,
    UI_SIZE_MIN, WindowFrame, WindowSize, normalize_log_file_mib, normalize_ui_size,
};
pub use snapshots::FsSnapshots;
pub use ssh_discover::{FsSshConfigDiscoverer, MAX_CONFIG_FILE_BYTES, MAX_CONFIG_FILES, discover_ssh_hosts};
pub use staged_transfers::{FsStagedTransferStore, MAX_STAGED_FILE_BYTES, StagedTransferStoreError};
pub use staged_transfers_crypto::{STAGED_TRANSFER_MAGIC, StagedTransferKey, StagedTransferKeyProvider};
pub use start_source::{
    START_SOURCE_CLI, START_SOURCE_FILE, START_SOURCE_SSH, clear_start_source, normalize_start_source,
    take_start_source, write_start_source,
};
pub use store_settings::{
    DEFAULT_PLACE, MasterKeyBackend, ParseMasterKeyBackendError, PlaceError, SecretStoreSettings,
};
pub use telemetry_settings::{
    TelemetrySettings, normalize_connected_editor, normalize_first_run_error, normalize_onboarding_milestone,
};
pub use templates::{FsTemplateStore, TEMPLATES_FILE};
pub use terminal_settings::{Bell, CursorStyle, OpenTerminalIn, RightClick, TerminalSettings, TerminalTheme};
#[cfg(target_os = "macos")]
pub use vault::KeychainVault;
pub use vault::{FileVault, KEYCHAIN_SERVICE, KeychainInteractionNotAllowed, disable_keychain_interaction};
pub use vault_choice::{SecretsBusy, Vault};
pub use vault_key_backend::resolve_master_key_backend;
pub use vault_recovery::{RecoveryKeyError, decode_recovery_key, encode_recovery_key_bytes};
pub use wsl_key_client::{
    VAULT_KEY_SOCKET_NAME, WSL_LOCKED_ERROR, current_uid, harden_key_holder_process,
    vault_key_socket_path, wsl_engine_detected,
};

/// Human-readable label of the local OS-backed secret store (`vault.enc`).
#[must_use]
pub fn local_vault_backend_label() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "macOS Keychain (vault.enc)"
    }
    #[cfg(not(target_os = "macos"))]
    {
        linux_keyring::backend_label()
    }
}
