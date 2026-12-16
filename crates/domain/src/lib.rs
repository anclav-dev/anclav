//! The domain of anclav: a profile is one private machine with a stable isolated device identity
//! and its own network exit.
//!
//! This crate is pure: no I/O, no clocks, no global randomness (callers pass an RNG).
//! Every value that reaches the guest is validated here, at construction.

mod activity;
mod addressing;
mod browser;
mod browser_logins;
mod browser_logins_db;
mod bundle;
mod component;
mod cpu;
mod crypto_primitives;
mod device;
mod disk_key;
mod endpoint;
mod entry;
mod ephemeral;
mod event_text;
mod exit_address;
mod exit_pin;
mod fault;
mod files;
mod folder;
mod harness;
mod host_build_mode;
mod idle;
mod ids;
mod image_id;
mod image_lists;
mod journal;
mod machine_events;
mod metadata_strip;
mod names;
mod naming;
mod network;
mod nss_aes;
mod nss_des3;
mod nss_gcm;
mod port_forward;
mod privacy;
mod processes;
mod profile;
mod profile_meta;
mod profile_name;
mod profile_style;
mod profile_vault;
mod project;
mod provider;
mod proxy;
mod proxy_library;
mod proxy_line;
mod reach;
mod resources;
mod secrets;
mod server;
mod server_health;
mod server_machine;
mod server_part;
mod server_secrets;
mod server_user;
mod size_text;
mod snapshot;
mod spelling;
mod sqlite_ddl;
mod sqlite_read;
mod ssh_exit;
mod sync_report;
mod template;
mod tor;
mod totp;
mod variables;
mod wireguard;

pub use activity::{Activity, Day, DayNumber, KEPT_DAYS, NAMED_DAYS, NAMED_PER_DAY, RefusedBy, Refuser};
pub use addressing::GuestAddressing;
pub use browser::{
    ADDON_BYTES_MAX, ADDON_CHUNK_BYTES, ADDON_FILES_MAX, ADDON_UNPACKED_MAX, ADDONS_MAX, AddonAnswer,
    AddonAsk, AddonError, AddonId, AddonManifest, BROWSER_ADDONS_DIR, BROWSER_DATA_DIR, BROWSER_DISPLAY,
    BROWSER_OPENER, BUNDLED_UBLOCK_DIR, BrowserAddon, BrowserChange, BrowserDeviceSnapshot, BrowserFault,
    BrowserFinding, BrowserOs, BrowserPage, BrowserPersona, BrowserSetting, BrowserTheme, BrowserUrl,
    COOKIE_BYTES_MAX, COOKIE_DOMAINS_SUMMARY_MAX, COOKIES_MAX, CORES_MAX, ClearKind, Cookie,
    CookieDomainCount, CookieError, CookieExportFormat, CookieFileError, CookieFormat, CookieImportFormat,
    Cookies, DISCARDED_TAB_USER_CHROME_CSS, DataAnswer, DataAsk, DataRefusal, Density, Desktop, Finding,
    FontGroups, FontStatus, FontSystem, GEO_JITTER_MAX_KM, GeoPoint, Geometry, ImportedFingerprint,
    LANGUAGES_MAX, LanguageTag, Languages, Level, MEDIA_MAX, Media, Noise, NoisePreset, ParsedCookieImport,
    PersonaError, Resolution, SCREENS, SESSION_BUNDLE_VERSION, START_PAGES_MAX, SameSite, ScreenError,
    Setting, SettingError, TAB_SLEEPER_REL_DIR, TAB_SLEEPER_USER_CHROME_PREF, UrlError, Voices, WEBGL_PAIRS,
    WebGlPair, WebRtc, browser_data_in, cookie_file, count_expired_cookies, exclude_cookies_by_domains,
    extract_xpi, filter_cookies_by_domains, font_families, format_cookie_export, format_device_snapshot_json,
    inspect_xpi, is_sha256_hex, jitter_place, normalize_cookie_domain, parse_amo_slug, parse_cookie_import,
    parse_cookies, parse_manifest, place_for_country, primary_locale_for_country,
    primary_timezone_for_country, screens_of, sha256_hex, shown_on, summarize_cookie_domains,
    summarize_cookie_domains_full, tab_sleeper_background_js, tab_sleeper_manifest_json,
    validate_archive_entry_path, webgl_pairs, zone_place,
};
pub use browser_logins::{
    BROWSER_LOGINS_MAX, BrowserLoginRevealed, BrowserLoginSummary, BrowserLoginsOutcome,
    decode_browser_logins,
};
pub use browser_logins_db::decode_browser_logins_db;
pub use bundle::{
    BUNDLE_FORMAT_VERSION, BUNDLE_MAX_DISK_BYTES, BUNDLE_MAX_PASSPHRASE_BYTES, BUNDLE_MIN_PASSPHRASE_LEN,
    BundleError, BundleExportInfo, BundleExportOptions, BundleExportReport, BundleImportOptions,
    BundleManifest, PortableProfile, count_portable_secrets, exit_preview, module_labels,
    validate_bundle_passphrase, validate_unlock_passphrase,
};
pub use component::{Component, Components};
pub use cpu::{CpuChoice, CpuError, CpuModel, CpuModelId, CustomCpu, IdCaps};
pub use device::{Device, DeviceError, Identity};
pub use disk_key::{DISK_KEY_BYTES, DISK_KEY_MAX_LEN, DiskKey, DiskKeyError, EncryptionError};
pub use endpoint::{
    CODEX_CONFIG, ConfigFile, ENDPOINTS_MAX, Endpoint, EndpointError, EndpointHeader, EndpointKind,
    EndpointName, EndpointUrl, HEADERS_MAX, KIMI_CONFIG, LOCAL_DOMAIN, LocalRoute, MODELS_MAX, ModelId,
    ModelsAsk, OPENCODE_CONFIG, Reach, add_endpoint, endpoint_named, harness_configs, harness_configs_with,
    parse_model_list, parse_model_list_for,
};
pub use entry::{
    DEFAULT_TOR_PORT, EntryConfig, EntryError, EntryOverride, EntryRoute, validate_entry_for_exit,
};
pub use ephemeral::{
    EPHEMERAL_ID_PREFIX, EPHEMERAL_TTL_MAX_SECS, EPHEMERAL_TTL_MIN_SECS, TtlError, ephemeral_profile_id,
    format_ttl, parse_ephemeral_ttl,
};
pub use exit_address::ExitAddress;
pub use exit_pin::{ExitPin, ExitPinError, PinMismatch, PinMode};
pub use fault::{Failure, Fault};
pub use files::{
    Bytes, CHUNK_BYTES, Entry, EntryKind, EntryName, FileAnswer, FileAsk, FileError, FileRefusal, FileRoot,
    GuestPath, IMAGE_MAX, ImageType, LIST_MAX, Listing, NAME_MAX, PATH_MAX, PREVIEW_MAX, Preview, TMP_PATH,
    TRANSFER_MAX, TRANSFERS_MAX, UPLOAD_FILES_MAX, is_hidden, shown, sniff, suggested_name, text_prefix,
};
pub use folder::{
    FOLDER_COLOR_MAX, FOLDER_COLOR_MIN, FOLDER_ID_LEN, FOLDER_NAME_MAX, FOLDERS_MAX, FolderError, FolderId,
    FolderName, ProfileFolder, check_folder_color,
};
pub use harness::{
    ACCOUNT_TEXT_MAX, Account, AccountAnswer, AccountAsk, AccountText, AccountTextError, Artifact,
    CachedHarnessEntry, CachedHarnessManifest, Credential, Digest, DigestHasher, HARNESS_ARTIFACT_MAX_BYTES,
    HARNESS_CACHE_ARCH, HARNESS_CACHE_MANIFEST_MAX_BYTES, HARNESS_CHUNK_BYTES, HARNESS_ROOT, Harness,
    HarnessCacheError, HarnessCacheKey, HarnessCacheSummary, HarnessPermissions, HarnessStageAnswer,
    HarnessStageAsk, HashedDigests, HttpsUrl, InnerPath, Install, InstallProgress, InstallStep,
    LAUNCHER_START, LaunchText, LaunchValue, LaunchVar, Opens, PROGRESS_EVERY, Pack, Package, Packing,
    PermissionMode, PermissionModeError, PlainName, PlanError, SignIn, Sum, VarName, content_length,
    digest_of_sum, due_updates, environment as harness_environment, in_use_script, install_plan,
    install_plan_for_version, install_plan_with_permission, parse_in_use, plan_title, progress_due,
    removal as harness_removal, version_order,
};
pub use host_build_mode::{HostBuildMode, HostBuildModeError};
pub use idle::{IdleReason, IdleState, IdleStatus};
pub use ids::{DiskSerial, IdError, MacAddr, MachineId, Uuid, VaultId};
pub use image_id::{
    IMAGE_BROWSER_LAYER, IMAGE_FILES, IMAGE_MANIFEST, IMAGE_SYSTEM_LAYER, image_id, is_image_id,
};
pub use journal::{
    BODY_KEPT, Dialect, JournalBody, JournalEntry, JournalRow, JournalSettings, Outcome, REDACTED, Redactor,
    Seen, Usage, WatchedHost, provider_of, record as journal_record, record_with as journal_record_with,
    tool_of, watched_hosts,
};
pub use machine_events::{
    EventKind, KEPT_DAYS as EVENT_DAYS, KEPT_EVENTS, MachineEvent, keep as keep_event, redact,
};
pub use metadata_strip::{
    METADATA_STRIP_MAX_BYTES, StripKind, StripOutcome, strip_file_metadata, supports_metadata_strip,
};
pub use names::{Hostname, Locale, NameError, Timezone, UserName};
pub use network::{Exit, ExitError, UrlPassword};
pub use port_forward::{
    GUEST_PORTS_MAX, GuestPort, PINNED_PORTS_MAX, PORT_PROCESS_MAX, PortError, PortStatus, is_reserved_port,
    merge_ports, normalize_pinned_ports, sanitize_process_name, set_pinned_port, validate_port,
};
pub use privacy::{BlockedBy, BlockedHost, EnvVar, PresetChange, PresetError, Presets};
pub use processes::{
    MachineProcess, ONE_CORE, PROCESS_ARGS_MAX, PROCESS_NAME_MAX, PROCESSES_MAX, ProcessKind, ProcessSample,
    ProcessSignal, SignalRefusal, process_text,
};
pub use profile::{Profile, ProfileId, ProfileIdError};
pub use profile_meta::{
    PROFILE_NOTES_MAX, PROFILE_TAG_MAX, PROFILE_TAGS_MAX, ProfileMetaError, normalize_notes, normalize_tag,
    normalize_tags, parse_tags_csv,
};
pub use profile_name::{PROFILE_NAME_MAX, ProfileNameError, profile_name};
pub use profile_style::{ProfileColor, ProfileIcon, ProfileStyleError};
pub use profile_vault::{
    ProfileVaultError, VAULT_ENTRIES_MAX, VAULT_ENTRY_ID_LEN, VAULT_LABEL_MAX, VAULT_NOTES_MAX,
    VAULT_SECRET_MAX, VAULT_TOTP_MAX, VAULT_URL_MAX, VAULT_USERNAME_MAX, VaultEntry, VaultEntryId,
    VaultEntryInput, VaultEntrySummary, VaultSecret,
};
pub use project::{
    FolderGuard, Forbidden, GUEST_WORK_DIR, Project, ProjectError, ProjectName, SyncLimits, add_project,
};
pub use provider::{ApiKey, Provider, ProviderError, SecretVar, session_secrets};
pub use proxy::{Credentials, Proxy, ProxyNames};
pub use proxy_library::{
    PROXY_ID_LEN, PROXY_NAME_MAX, ProxyCheck, ProxyId, ProxyKey, ProxyLibraryError, ProxySecrets, SavedProxy,
    check_proxy_name,
};
pub use proxy_line::{
    BULK_MAX_LINES, BulkEntry, BulkInvalid, BulkParseResult, ParsedProxy, ProxyKind, ProxyLine,
    ProxyLineError,
};
pub use reach::{ExitReach, HTTPS_PORT, HostOutcome, HostReach, NeededBy, NeededHost, Reached, needed_hosts};
pub use resources::{ResourceError, ResourceLimits, ResourceWarning, Resources, SizeRange};
pub use secrets::{ExitSecrets, ProfileSecrets, PublicExit, PublicProxy, PublicWireGuard};
pub use server::{
    Arch, KeyName, Location, PublicKey, SERVER_NAME_MAX, SSH_PORT, Server, ServerError, ServerHost, ServerId,
    ServerKey, ServerMode, ServerName, ServerUser,
};
pub use server_health::{
    CPU_SPOOF_MIN_KERNEL, DIRECT_FREE_MIN_GIB, FREE_MIN_GIB, Kvm, PROBE, ServerFacts, ServerHealth,
    ServerHop, ServerProblem, parse_boot_id, parse_kernel_version, probe,
};
pub use server_machine::{CryptState, MachineCommand, MachineReport, UnitState, machine_command};
pub use server_part::{
    DEFAULT_FOLDER, HELPER, PartError, PartVersion, Prepared, RemoteFolder, Sha256Hex, tarball_path,
};
/// The scripts that put the remote part on a server (ADR 0019).
pub mod part_scripts {
    pub use crate::server_part::{install, prepare, uninstall, unpack};
}
pub use server_secrets::{PrivateKey, ServerSecrets, check_route};
pub use server_user::{
    DEDICATED_SERVER_USER, PUBLIC_KEY_MAX_BYTES, parse_authorized_key_line, setup_dedicated_user_script,
};
pub use size_text::{SizeTextError, parse_size_mib};
pub use snapshot::{
    SNAPSHOT_ID_MAX_LEN, SNAPSHOT_NAME_MAX_LEN, SNAPSHOTS_MAX_PER_PROFILE, SnapshotError, SnapshotId,
    SnapshotMeta, default_snapshot_name, validate_snapshot_name,
};
pub use sqlite_read::{
    SqlTable, SqlValue, apply_wal as apply_sqlite_wal, read_table as read_sqlite_table,
    read_table_with_wal as read_sqlite_table_with_wal,
};
pub use ssh_exit::{
    DEFAULT_SSH_PORT, MAX_SSH_PASSPHRASE_BYTES, MAX_SSH_PRIVATE_KEY_BYTES, PublicSshExit, SshExit,
    SshExitError, parse_ssh_exit_url, ssh_host_key_fingerprint, validate_ssh_host, validate_ssh_host_key,
    validate_ssh_passphrase, validate_ssh_port, validate_ssh_private_key, validate_ssh_user,
};
pub use sync_report::{GuestVersion, REPORT_PATHS, SyncReport, ToReview};
pub use template::{
    ProfileTemplate, TEMPLATE_ID_LEN, TEMPLATE_NAME_MAX, TEMPLATES_MAX, TemplateError, TemplateExit,
    TemplateId, TemplateName,
};
pub use tor::{
    ONION_V3_LABEL_LEN, TOR_BRIDGE_LINE_MAX, TOR_BRIDGE_TRANSPORTS, TOR_BRIDGES_MAX, TorConfig, TorError,
    is_onion_host, is_valid_onion_v3, validate_bridge_line,
};
pub use totp::{
    DEFAULT_TOTP_DIGITS, DEFAULT_TOTP_PERIOD, TotpAlgorithm, TotpCode, TotpConfig, generate_totp, parse_totp,
};
pub use variables::{SecretName, SecretValue, VariableError};
pub use wireguard::{
    DEFAULT_TUNNEL_DNS, DEFAULT_TUNNEL_MTU, Ipv4Net, WgEndpoint, WgKey, WireGuard, WireGuardError,
};
