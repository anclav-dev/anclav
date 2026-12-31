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
mod civil_time;
mod component;
mod computer_tools;
mod cpu;
mod crypto;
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
#[cfg(test)]
mod fixtures_out;
mod folder;
mod harness;
mod hex_util;
mod host_build_mode;
mod idle;
mod ids;
mod image_id;
mod image_lists;
mod ip_class;
mod journal;
mod jsonc;
mod machine_events;
mod metadata_strip;
mod names;
mod naming;
mod network;
mod permission;
mod port_forward;
mod privacy;
mod process_numbers;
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
mod quoting;
mod reach;
mod resources;
mod secrets;
mod server;
mod server_exit_key;
mod server_health;
mod server_login;
mod server_machine;
mod server_part;
mod server_part_skew;
mod server_secrets;
mod server_swap;
mod server_text;
mod server_user;
mod server_via;
mod shell_export;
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
pub mod zip_read;

pub use activity::{Activity, Day, DayNumber, KEPT_DAYS, NAMED_DAYS, NAMED_PER_DAY, RefusedBy, Refuser};
pub use addressing::GuestAddressing;
pub use browser::{
    ADDON_BYTES_MAX, ADDON_CHUNK_BYTES, ADDON_FILES_MAX, ADDON_UNPACKED_MAX, ADDONS_MAX, AddonAnswer,
    AddonAsk, AddonError, AddonId, AddonManifest, BROWSER_ADDONS_DIR, BROWSER_DATA_DIR, BROWSER_DISPLAY,
    BROWSER_OPENER, BUNDLED_UBLOCK_DIR, BrowserAddon, BrowserChange, BrowserDeviceSnapshot, BrowserFault,
    BrowserFinding, BrowserOs, BrowserPage, BrowserPersona, BrowserSetting, BrowserTab, BrowserTabs,
    BrowserTheme, BrowserUrl, COOKIE_BYTES_MAX, COOKIE_DOMAINS_SUMMARY_MAX, COOKIES_MAX, CORES_MAX,
    ClearKind, Cookie, CookieDomainCount, CookieError, CookieExportFormat, CookieFileError, CookieFormat,
    CookieImportFormat, Cookies, DISCARDED_TAB_USER_CHROME_CSS, DataAnswer, DataAsk, DataRefusal, Density,
    Desktop, Finding, FontGroups, FontStatus, FontSystem, GEO_JITTER_MAX_KM, GeoPoint, Geometry,
    ICON_KEY_LEN, IconKey, ImportedFingerprint, LANGUAGES_MAX, LEGACY_TAB_SLEEPER_REL_DIR, LanguageTag,
    Languages, Level, MEDIA_MAX, Media, Noise, NoisePreset, PERSONA_RESOLVER, ParsedCookieImport,
    PersonaError, Resolution, SCREENS, SESSION_BUNDLE_VERSION, START_PAGES_MAX, SameSite, ScreenError,
    SentTab, Setting, SettingError, TAB_ICON_MAX, TAB_ICONS_MAX, TAB_LIST_FILES, TAB_LIST_HOST,
    TAB_LIST_HOST_DIRS, TAB_LIST_HOST_FILE, TAB_LIST_HOST_PATH, TAB_LIST_ID, TAB_LIST_REL_DIR,
    TAB_SLEEPER_FILES, TAB_SLEEPER_REL_DIR, TAB_SLEEPER_USER_CHROME_PREF, TAB_TITLE_MAX, TAB_URL_MAX,
    TABS_MAX, TABS_TOTAL_MAX, TabIcon, TabIconError, TabsReceiver, TabsSender, TabsUpdate, UrlError, Voices,
    WEBGL_PAIRS, WebGlPair, WebRtc, browser_data_in, cookie_file, count_expired_cookies,
    exclude_cookies_by_domains, extract_xpi, filter_cookies_by_domains, font_families, format_cookie_export,
    format_device_snapshot_json, inspect_xpi, is_sha256_hex, jitter_place, manifest_gecko_id,
    normalize_cookie_domain, parse_amo_slug, parse_cookie_import, parse_cookies, parse_manifest,
    place_for_country, primary_locale_for_country, primary_timezone_for_country, screens_of, sha256_hex,
    shown_on, summarize_cookie_domains, summarize_cookie_domains_full, tab_list_background_js,
    tab_list_host_json, tab_list_manifest_json, tab_sleeper_background_js, tab_sleeper_manifest_json,
    validate_archive_entry_path, webgl_pairs, zone_place,
};
pub use browser_logins::{
    BROWSER_LOGINS_MAX, BrowserLoginRevealed, BrowserLoginSummary, BrowserLoginsOutcome,
    decode_browser_logins,
};
pub use browser_logins_db::decode_browser_logins_db;
pub use bundle::{
    BUNDLE_FORMAT_VERSION, BUNDLE_MAX_DISK_BYTES, BUNDLE_MAX_PASSPHRASE_BYTES, BUNDLE_MAX_USER_DATA_BYTES,
    BUNDLE_MAX_USER_DATA_ENTRIES, BUNDLE_MIN_PASSPHRASE_LEN, BUNDLE_SPARSE_VERSION, BUNDLE_USER_DATA_VERSION,
    BundleDiskMode, BundleError, BundleExportInfo, BundleExportOptions, BundleExportReport,
    BundleImportOptions, BundleManifest, PortableProfile, count_portable_secrets, exit_preview,
    module_labels, validate_bundle_passphrase, validate_unlock_passphrase,
};
pub use civil_time::UtcDateTime;
pub use component::{Component, Components};
pub use computer_tools::{
    CUSTOM_TOOL_ID_MAX, CUSTOM_TOOL_NAME_MAX, CUSTOM_TOOL_PATH_MAX, CUSTOM_TOOLS_MAX, CustomTool,
    CustomToolError, CustomToolKind, PermissionsState, ToolAsk, ToolAskKind, ToolRun, ToolRunResult,
    custom_tool_id,
};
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
pub use fault::{Failure, Fault, SyncRefusal};
pub use files::{
    Bytes, CHUNK_BYTES, Entry, EntryKind, EntryName, FileAnswer, FileAsk, FileError, FileRefusal, FileRoot,
    GuestPath, IMAGE_MAX, ImageType, LIST_MAX, Listing, NAME_MAX, PATH_MAX, PREVIEW_MAX, Preview, TMP_PATH,
    TRANSFER_MAX, TRANSFERS_MAX, UPLOAD_FILES_MAX, is_hidden, shown, shown_lines, shown_text, sniff,
    suggested_name, text_prefix,
};
pub use folder::{
    FOLDER_COLOR_MAX, FOLDER_COLOR_MIN, FOLDER_ID_LEN, FOLDER_NAME_MAX, FOLDERS_MAX, FolderError, FolderId,
    FolderName, ProfileFolder, check_folder_color,
};
pub use harness::{
    ACCOUNT_POINTER, ACCOUNT_TEXT_MAX, ACCOUNTS_DIR, ACCOUNTS_MAX, Account, AccountAnswer, AccountAsk,
    AccountSet, AccountSetError, AccountSlot, AccountText, AccountTextError, Artifact, BootAccounts,
    CachedHarnessEntry, CachedHarnessManifest, Credential, DIRECT_HARNESS_DIR, Digest, DigestHasher,
    HARNESS_ARTIFACT_MAX_BYTES, HARNESS_CACHE_ARCH, HARNESS_CACHE_MANIFEST_MAX_BYTES, HARNESS_CHUNK_BYTES,
    HARNESS_ROOT, Harness, HarnessCacheError, HarnessCacheKey, HarnessCacheSummary, HarnessPermissions,
    HarnessStageAnswer, HarnessStageAsk, HashedDigests, HttpsUrl, InnerPath, Install, InstallProgress,
    InstallStep, LAUNCHER_START, LEGACY_DIRECT_HARNESS_DIR, LaunchText, LaunchValue, LaunchVar, Opens,
    PROGRESS_EVERY, Pack, Package,
    Packing, PermissionMode, PermissionModeError, PlainName, PlanError, SLOT_ID_MAX, SLOT_NAME_MAX,
    SettledSet, SignIn, SignInFolder, SlotId, SlotName, Sum, UpdateCheck, VarName, content_length,
    digest_of_sum, due_updates, environment as harness_environment, harness_of_program, in_use_script,
    install_plan, install_plan_for_version, install_plan_with_permission, parse_in_use, plan_title,
    progress_due, removal as harness_removal, version_order,
};
pub use hex_util::{
    PercentDecodeError, hex_encode, is_lower_hex, random_hex, strict_percent_decode,
    strict_percent_decode_zeroizing,
};
pub use host_build_mode::{HostBuildMode, HostBuildModeError};
pub use idle::{IdleReason, IdleState, IdleStatus};
pub use ids::{DiskSerial, IdError, MacAddr, MachineId, Uuid, VaultId};
pub use image_id::{
    IMAGE_BROWSER_LAYER, IMAGE_FILES, IMAGE_MANIFEST, IMAGE_SYSTEM_LAYER, image_id, is_image_id,
};
pub use ip_class::{
    IpClass, classify_ip, classify_v4, classify_v6, embedded_v4, is_public_ip, is_public_v4, is_public_v6,
};
pub use journal::{
    BODY_KEPT, Dialect, JournalBody, JournalEntry, JournalRow, JournalSettings, Outcome, REDACTED, Redactor,
    Seen, Usage, WatchedHost, provider_of, record as journal_record, record_with as journal_record_with,
    tool_of, watched_hosts,
};
pub use jsonc::from_jsonc;
pub use machine_events::{
    EventKind, KEPT_DAYS as EVENT_DAYS, KEPT_EVENTS, MachineEvent, TOOL_FACT_ALLOWED_BY, TOOL_FACT_ARGS,
    TOOL_FACT_DURATION_MS, TOOL_FACT_PROJECT, TOOL_FACT_RESULT, TOOL_FACT_TOOL, ToolRunRecord,
    keep as keep_event, redact, redacted_shown, tool_runs_from_events,
};
pub use metadata_strip::{
    METADATA_STRIP_MAX_BYTES, StripKind, StripOutcome, strip_file_metadata, supports_metadata_strip,
};
pub use names::{Hostname, Locale, NameError, Timezone, UserName, home_dir};
pub use network::{Exit, ExitError, UrlPassword};
pub use permission::{
    AllowedBy, Answer, Answered, Decision, Grant, Isolation, Permission, Permissions, answered, decide,
    plugin_subject, profile_subject, tool_capability,
};
pub use port_forward::{
    GUEST_PORTS_MAX, GuestPort, PINNED_PORTS_MAX, PORT_PROCESS_MAX, PortError, PortStatus, is_reserved_port,
    merge_ports, normalize_pinned_ports, sanitize_process_name, set_pinned_port, validate_port,
};
pub use privacy::{BlockedBy, BlockedHost, EnvVar, PresetChange, PresetError, Presets};
pub use process_numbers::{NetUse, ProcessDetail, ProcessNumbers, ProcessReads};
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
pub use quoting::{NulByteError, shell_quote, shell_quote_single, sql_quote_literal};
pub use reach::{ExitReach, HTTPS_PORT, HostOutcome, HostReach, NeededBy, NeededHost, Reached, needed_hosts};
pub use resources::{ResourceError, ResourceLimits, ResourceWarning, Resources, SizeRange};
pub use secrets::{ExitSecrets, ProfileSecrets, PublicExit, PublicProxy, PublicWireGuard};
pub use server::{
    Arch, KeyName, Location, PublicKey, SERVER_NAME_MAX, SSH_PORT, Server, ServerError, ServerHost, ServerId,
    ServerKey, ServerMode, ServerName, ServerUser,
};
pub use server_health::{
    CPU_IDENTITY_MIN_KERNEL, DIRECT_FREE_MIN_GIB, FREE_MIN_GIB, Kvm, PROBE, PROBE_LIMIT, ServerFacts,
    ServerHealth, ServerHop, ServerProblem, parse_boot_id, parse_kernel_version, probe,
};
pub use server_login::{KeySetupError, PasswordMethod, SshRefusal, add_login_key_script};
pub use server_machine::{
    CryptState, MachineCommand, MachineReport, OwnerToken, UnitState, machine_command, owned_command,
};
pub use server_part::{
    DEFAULT_FOLDER, HELPER, PartError, PartVersion, Prepared, RemoteFolder, Sha256Hex, tarball_path,
};
pub use server_part_skew::{PartSkew, part_skew};
/// The scripts that put the remote part on a server (ADR 0019).
pub mod part_scripts {
    pub use crate::server_part::{install, prepare, uninstall, unpack};
}
pub use server_exit_key::{
    EXIT_KEY_OPTIONS, EXIT_KEY_PROBE, ExitKeyHolder, ExitKeyProbe, RootBy, TUNNEL_USER, exit_key_line,
    exit_key_public, install_exit_key_script, remove_exit_key_script, tunnel_key_script,
};
pub use server_secrets::{PrivateKey, ServerSecrets, check_route};
pub use server_swap::{
    SWAP_OFF_NEEDS_ROOT, SWAP_OFF_NO_ROOM, SwapOffSaid, swap_off_command, swap_off_script,
};
pub use server_user::{
    DEDICATED_SERVER_USER, PUBLIC_KEY_MAX_BYTES, parse_authorized_key_line, setup_dedicated_user_script,
};
pub use server_via::{check_via, gone_through};
pub use shell_export::shell_exported;
pub use size_text::{SizeTextError, parse_size_mib};
pub use snapshot::{
    SNAPSHOT_ID_MAX_LEN, SNAPSHOT_NAME_MAX_LEN, SNAPSHOTS_MAX_PER_PROFILE, SnapshotError, SnapshotId,
    SnapshotMeta, default_snapshot_name, validate_snapshot_name,
};
pub use sqlite_read::{
    SqlTable, SqlValue, SqlitePages, apply_wal as apply_sqlite_wal, has_table_in as sqlite_has_table_in,
    read_table as read_sqlite_table, read_table_in as read_sqlite_table_in,
    read_table_with_wal as read_sqlite_table_with_wal,
};
pub use ssh_exit::{
    DEFAULT_SSH_PORT, MAX_SSH_PASSPHRASE_BYTES, MAX_SSH_PRIVATE_KEY_BYTES, PublicSshExit, PublicSshJumpHost,
    SshExit, SshExitError, SshJumpHost, parse_ssh_exit_url, ssh_host_key_fingerprint, validate_ssh_host,
    validate_ssh_host_key, validate_ssh_passphrase, validate_ssh_port, validate_ssh_private_key,
    validate_ssh_user,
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
