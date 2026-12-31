//! Use cases of Anclav and the ports they need.
//!
//! The use cases decide *what* happens (provision a changed device, then boot; reuse a
//! warm machine); adapters behind the ports decide *how* (libkrun, files, processes).

mod account_sets;
mod accounts;
mod boot;
mod browser;
mod browser_addons;
mod browser_cookies;
mod browser_data;
mod browser_fonts;
mod browser_install;
mod browser_logins;
mod browser_settings;
mod browser_transfer;
mod browser_update;
mod bundle;
mod by_location;
mod check;
mod check_entry;
mod endpoints;
mod entry;
mod ephemeral;
mod error;
mod events;
mod events_watch;
mod files;
mod folders;
mod harness_cache;
mod harness_permissions;
mod harness_updates;
mod harnesses;
mod host_build;
mod host_provider_discover;
mod image_ports;
mod image_update;
mod images;
mod journal;
mod machine_projects;
mod machines;
mod panic_lock;
mod ports;
mod ports_events;
mod ports_fonts;
mod ports_harness_cache;
mod processes;
mod profile_vault;
mod profiles;
mod profiles_forget;
mod providers;
mod proxies;
mod reach;
mod ready;
mod recover;
mod reputation;
mod review;
mod secret_move;
mod secret_store;
mod server_autostart;
mod server_claims;
mod server_pending;
mod servers;
mod servers_check;
mod servers_edit;
mod servers_exit_key;
mod servers_install;
mod servers_key;
mod servers_swap;
mod servers_user;
mod servers_via;
mod since_boot;
mod snapshots;
mod ssh_discover;
mod ssh_exit_link;
mod ssh_exit_probe;
mod staged_transfer;
mod stored;
mod templates;

#[cfg(test)]
mod fakes;

pub use account_sets::AccountsRefusal;
pub use accounts::AccountsRead;
pub use boot::{
    BootMode, BootPlan, EnabledToolPlan, GuestSettings, HostBuildPlan, IdlePolicy, NetworkPlan, ProjectPlan,
    kernel_cmdline,
};
pub use browser::{BrowserCap, BrowserRequest, BrowserService, BrowserStatus, browser_cap};
pub use browser_addons::{AddonFetcher, FetchedAddon, InspectedAddon};
pub use browser_cookies::{CommitCookieImportOutcome, CookieImportPreview, PreparedCookieExport};
pub use browser_data::{BROWSER_DATA_CLOSE_POLL, BROWSER_DATA_CLOSE_TIMEOUT, Exported, Imported};
pub use browser_fonts::FontsService;
pub use browser_logins::{BrowserLoginsList, BrowserLoginsService, browser_login_to_vault_input};
pub use browser_transfer::{
    BrowserTransferService, DeviceHints, ENGINE_AND_EXIT_NOTE, SessionTransferRequest, SessionTransferResult,
    TRANSFER_COOKIES_MAX, TRANSFER_PAYLOAD_BYTES_MAX, TransferCookie, TransferError, validate_transfer_parts,
};
pub use browser_update::{
    BrowserUpdateError, BrowserUpdateReport, BrowserUpdateService, CamoufoxRelease, CamoufoxReleases,
    PINNED_CAMOUFOX_TAG, active_browser_override, active_browser_override_sha256, base_camoufox_tag,
    is_newer_tag, is_valid_camoufox_tag, override_beats_image,
};
pub use bundle::{
    DiskFileInfo, GuestUserData, ProfileBundlePort, ProfileBundleService, StagedDisk, StagedUserData,
    UnpackedBundle, WriteBundleRequest,
};
pub use by_location::ByLocation;
pub use check::{Finding, GUEST_SCRIPT, PrivacyReport, analyze, privacy_check};
pub use check_entry::{CheckRoute, check_entry};
pub use endpoints::{EndpointService, EndpointView, EndpointsView};
pub use entry::{
    BootEntry, EntryTunnel, NoEntryTunnel, ProfileEntryChoice, SshEntry, check_entry_ready,
    default_entry_config, effective_entry_route, profile_entry_config, resolve_boot_entry,
    save_default_entry, set_profile_entry,
};
pub use ephemeral::{PruneEphemeralReport, now_unix_secs};
pub use error::{
    AdapterError, AppError, CpuIdentityUnsupported, ExitOnLoginUser, NoAnswer, NotYetOnServer,
    ServerPartSkew, SyncStateSealed, VmmTooOld,
};
pub use events::{EventJournal, LookOutcome, PersonDid, ReachResult};
pub use files::{FileService, Progress};
pub use folders::{FolderLock, FolderService, FolderStore};
pub use harness_cache::{HarnessCacheService, PrefetchOutcome};
pub use harness_updates::{HarnessUpdate, UpdateOutcome};
pub use harnesses::{HarnessService, HarnessView, Installed};
pub use host_build::{
    HostBuildApproval, HostBuildOutcome, HostBuildProgram, HostBuildRequest, HostBuildRunner,
    HostBuildService, HostBuildTrustLock, HostBuildTrustStore, TRUST_DIGEST_HEX_LEN, is_valid_trust_digest,
};
pub use host_provider_discover::{
    DiscoveredHostConfig, HostConfigDestination, HostProviderDiscoverer, ImportHostConfigsOutcome,
    ResolvedHostConfig, import_host_configs, preview_host_configs, unique_endpoint_name,
};
pub use image_ports::{
    BrowserOverride, ImageImport, ImageOffer, ImageProgress, ImageReleases, ImageStep, ReleaseRefusal,
};
pub use image_update::{ImageInstalled, ImageUpdate};
pub use images::{ImageService, Removed};
pub use journal::{JournalPage, JournalService, JournalView, RequestJournal};
pub use machine_projects::{MachineFolder, project_name};
pub use machines::{HostBuildPlanProvider, LogPolicy, MachineService, ModeTake, StartOutcome};
pub use panic_lock::{PanicLockOutcome, panic_lock_local};
pub use ports::{
    ActivityLog, BaseImage, Blocked, CachedArtifact, Connection, ConnectionLog, ConnectionOutcome,
    ExitReachability, ExitState, FontDisk, GuestShell, HarnessAccounts, HarnessCache, HarnessCacheCleared,
    HarnessDownloadError, HarnessDownloader, HostFacts, HostFile, HostFiles, HostInfo, HostKey, HostValue,
    ImageCatalog, KeptImages, LocalCrypt, LocalPart, MachineDisks, MachinePhase, MachineProcesses,
    MachineReach, MachineRuntime, MachineState, NewKey, NoHarnessCache, NoProxies, NoopLocalCrypt, NotOut,
    OnceLogin, OwnKeyInfo, ProcessFeed, ProfileLock, ProfileStore, ProjectSync, ProxyBatchCheck, ProxyLock,
    ProxyStore, ProxyVault, Ran, Refuser, RemoteHost, RuntimeStatus, SecretVault, ServerParts, ServerStore,
    ServerVault, SnapshotStore, SshKeys, StoredImage, TextDiff, Unreached, UnreadableProfile,
};
pub use ports_events::EventLog;
pub use processes::ProcessService;
pub use profile_vault::{ProfileVaultService, VaultBulkImportOutcome, vault_label_from_hostname};
pub use profiles::{
    EncryptProfileOutcome, ExitAsker, NewProfileOptions, ProfileService, ProjectOptions, SavedDevice,
    agent_may_set_exit,
};
pub use profiles_forget::LeftOnServer;
pub use providers::{Applied, ProviderService};
pub use proxies::{BulkImportItem, BulkImportReport, ListedProxy, ProxyLibraryService, SaveProxyInput};
pub use reach::ReachService;
pub use ready::{
    IsolationCheck, NetworkCheck, ProfileReadyReport, ReadyService, ReadyStatus, compute_status,
};
pub use recover::{RecoverWith, Recovered};
pub use reputation::{
    IpReputationKeys, IpReputationKeysStatus, IpReputationProvider, load_reputation_keys,
    reputation_keys_status, resolve_profile_ip_quality_route, resolve_saved_proxy_ip_quality_route,
    set_reputation_key,
};
pub use review::{FileReview, ReviewService};
pub use secret_move::{MoveItem, MoveKey, MoveStep, Moved, move_secrets, secrets_to_move};
pub use secret_store::{SecretStore, StoreError, StoreKind, StoreState, StoreStatus};
pub use server_autostart::{
    AutoStartOutcome, BootIdResult, ProfileAutoStart, RebootCheck, ServerAutoStartService,
    ServerAutoStartStore,
};
pub use server_pending::ServerPending;
pub use servers::{KeyChoice, NewServer, ServersService};
pub use servers_edit::UpdateServer;
pub use servers_exit_key::{ExitFor, ExitKey};
pub use servers_install::InstallStep;
pub use servers_key::key_refused;
pub use servers_swap::SwapOff;
pub use since_boot::SinceBoot;
pub use snapshots::SnapshotService;
pub use ssh_discover::{DiscoveredSshHost, SshConfigDiscoverer, filter_unadded_ssh_hosts};
pub use ssh_exit_link::{SSH_EXIT_SERVERS_CHANGE, kept_for, routed_at};
pub use ssh_exit_probe::{ProbeFrom, keyscan_on_server, ssh_exit_probe_from};
pub use staged_transfer::{
    STAGED_TRANSFER_ID_HEX_LEN, STAGED_TRANSFER_TTL_SECS, STAGED_TRANSFERS_MAX, StagedDomainSummary,
    StagedTransfer, filter_cookies_for_domains, generate_transfer_id, inferred_country, is_staged_expired,
    is_valid_transfer_id, normalize_domain_label, snap_language, snap_os, snap_screen, snap_timezone,
    summarize_staged_domains,
};
pub use templates::{SaveTemplateInput, TemplateLock, TemplateService, TemplateStore};
