//! What one boot of a machine needs: the plan the runtime turns into a VM.

use std::path::PathBuf;
use std::time::Duration;

use anclav_domain::{
    BROWSER_OPENER, BlockedBy, BlockedHost, BootAccounts, CpuChoice, CpuModelId, DiskSerial, Endpoint,
    EndpointKind, EnvVar, Exit, ExitPin, GuestAddressing, Hostname, JournalSettings, Locale, MacAddr,
    MachineId, Profile, Project, SecretVar, Timezone, UserName, Uuid, harness_environment,
};

#[path = "boot_host_build.rs"]
mod host_build;
pub use host_build::{EnabledToolPlan, HostBuildPlan};

use crate::entry::BootEntry;
use crate::ports::BaseImage;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootMode {
    /// Apply the device inside the guest, then power off.
    Provision,
    Run,
}

/// The parts of the device the guest applies itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestSettings {
    pub revision: u32,
    pub hostname: Hostname,
    pub user: UserName,
    pub authorized_keys: Vec<String>,
    pub machine_id: MachineId,
    pub fs_uuid: Uuid,
    pub part_uuid: Uuid,
    pub timezone: Timezone,
    pub locale: Locale,
    /// Set in every login and ssh session on every boot (presets, updaters off).
    pub environment: Vec<EnvVar>,
    /// The providers' keys, for a running machine's sessions only (ADR 0011).
    pub secrets: Vec<SecretVar>,
    /// The person's own model endpoints, for the harnesses' files (ADR 0016).
    pub endpoints: Vec<Endpoint>,
    /// The harnesses' accounts, numbers only (ADR 0037).
    pub accounts: BootAccounts,
}

/// The machine's network: the exit on the host side, the addresses on the guest side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkPlan {
    pub exit: Exit,
    /// The SSH exit reaches its kept server through the machine's server link
    /// (ADR 0034), started with the machine.
    pub exit_link: bool,
    /// Optional fail-closed first hop before `exit` (ADR 0029); `Direct` by default.
    pub entry: BootEntry,
    /// Optional fail-closed lock on the observed exit IP or country.
    pub exit_pin: ExitPin,
    pub addressing: GuestAddressing,
    /// Days the connection log keeps its lines; a setting for the app to offer.
    pub log_keep_days: u32,
    /// Per-file connection log rotation limit in MiB (`1..=250`, default `5`).
    pub log_file_mib: u32,
    /// Names refused before any exit (the profile's presets and its own list).
    pub blocked: Vec<(BlockedHost, BlockedBy)>,
}

/// A project to keep in sync while the machine runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectPlan {
    pub project: Project,
    /// Its folder in the guest (`~/work/<name>` of the profile's user).
    pub guest_path: String,
}

impl ProjectPlan {
    /// The profile's projects in the home of `user`: the profile's own on a boot,
    /// the one it booted with for a running machine.
    pub fn of(profile: &Profile, user: &UserName) -> Vec<Self> {
        let user = user.as_str();
        profile
            .projects
            .iter()
            .map(|p| Self {
                guest_path: p.guest_path(user),
                project: p.clone(),
            })
            .collect()
    }
}

/// What a running machine does when nothing in it is used for a while; none: never.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IdlePolicy {
    /// It gives the host back what memory it can.
    pub give_back_after: Option<Duration>,
    /// It stops, the orderly way.
    pub stop_after: Option<Duration>,
    /// Keeps this machine awake regardless of `stop_after`.
    pub keep_awake: bool,
    /// Optional delay before sleeping an unviewed browser (Stage 2).
    pub browser_sleep_after: Option<Duration>,
}

impl IdlePolicy {
    /// Combines this global policy with a profile's `keep_awake` setting.
    #[must_use]
    pub const fn for_profile(self, keep_awake: bool) -> Self {
        Self {
            keep_awake: self.keep_awake || keep_awake,
            ..self
        }
    }
}

/// How long the connection log keeps lines unless the person chooses otherwise.
pub const DEFAULT_LOG_KEEP_DAYS: u32 = 7;
/// Default per-file connection log rotation limit in MiB (`1..=250`).
pub const DEFAULT_LOG_FILE_MIB: u32 = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BootPlan {
    pub mode: BootMode,
    pub name: String,
    pub cpus: u8,
    pub memory_mib: u32,
    pub kernel: PathBuf,
    pub initrd: PathBuf,
    pub cmdline: String,
    pub disk: PathBuf,
    pub disk_serial: DiskSerial,
    pub mac: MacAddr,
    pub midr: Option<u64>,
    pub id_caps: Option<[u64; 6]>,
    pub guest: GuestSettings,
    pub network: NetworkPlan,
    pub projects: Vec<ProjectPlan>,
    /// What anclav runs in the machine (ADR 0012), attached read-only.
    pub system_layer: PathBuf,
    /// Read-only browser layer, attached when the profile has the browser on (ADR 0018).
    pub browser_layer: Option<PathBuf>,
    /// Read-only font disk for the browser's claimed OS (ADR 0013), on run boots.
    pub browser_fonts: Option<PathBuf>,
    /// Optional local Camoufox override disk (`camoufox-override.iso`), on run boots.
    pub browser_override: Option<PathBuf>,
    pub idle: IdlePolicy,
    /// The agents' request journal (ADR 0025): a run boot's only.
    pub journal: JournalSettings,
    /// Opt-in sandboxed macOS host build bridge (`vsock:7003`, ADR 0030): OFF by default.
    pub host_build: Option<HostBuildPlan>,
    /// Guest TCP ports pinned to auto-forward to `127.0.0.1` whenever they listen (ADR 0023).
    pub pinned_ports: Vec<u16>,
    /// Where the machine keeps its records (connections, journal, console, days,
    /// sync state): inside an encrypted local profile's container; none: its run folder.
    pub records: Option<PathBuf>,
}

/// The command line an ordinary Debian install boots with. `root_fs_uuid` is read from
/// the disk itself before every boot (`MachineDisks::root_fs_uuid`), so it is right
/// even when a provisioning boot was cut short after renaming the filesystem.
pub fn kernel_cmdline(kernel_release: &str, root_fs_uuid: &str) -> String {
    format!("BOOT_IMAGE=/boot/vmlinuz-{kernel_release} root=UUID={root_fs_uuid} ro console=hvc0 quiet")
}

impl BootPlan {
    /// The plan with the providers' keys for the guest's sessions.
    #[must_use]
    pub fn with_secrets(mut self, secrets: Vec<SecretVar>) -> Self {
        self.guest.secrets = secrets;
        self
    }

    /// Enables the opt-in sandboxed host build bridge for a run boot (ADR 0030).
    #[must_use]
    pub fn with_host_build(mut self, host_build: HostBuildPlan) -> Self {
        self.host_build = (self.mode == BootMode::Run).then_some(host_build);
        self
    }

    /// `exit` is the profile's exit joined with its secrets; `image` is one that
    /// [`BaseImage::fits`] (an image without a system layer gets an empty path).
    pub fn new(
        mode: BootMode,
        profile: &Profile,
        exit: Exit,
        image: &BaseImage,
        disk: PathBuf,
        public_key: String,
        root_fs_uuid: &str,
    ) -> Self {
        let d = &profile.device;
        let (midr, id_caps) = cpu_override_for(profile);
        Self {
            mode,
            name: profile.id.to_string(),
            cpus: profile.resources.cores,
            memory_mib: profile.resources.memory_mib,
            kernel: image.kernel.clone(),
            initrd: image.initrd.clone(),
            cmdline: kernel_cmdline(&image.kernel_release, root_fs_uuid),
            disk,
            disk_serial: d.disk_serial.clone(),
            mac: d.mac,
            midr,
            id_caps,
            guest: GuestSettings {
                revision: profile.device_revision,
                hostname: d.hostname.clone(),
                user: d.user.clone(),
                authorized_keys: vec![public_key],
                machine_id: d.machine_id.clone(),
                fs_uuid: d.fs_uuid.clone(),
                part_uuid: d.part_uuid.clone(),
                timezone: d.timezone.clone(),
                locale: d.locale.clone(),
                environment: environment(profile, image),
                secrets: Vec::new(),
                endpoints: profile.endpoints.clone(),
                accounts: profile.boot_accounts(),
            },
            network: NetworkPlan {
                addressing: GuestAddressing::for_profile(profile.id.as_str(), &d.machine_id)
                    .with_mtu(exit.guest_mtu()),
                exit,
                exit_link: false,
                entry: BootEntry::Direct,
                exit_pin: if mode == BootMode::Run {
                    profile.exit_pin.clone()
                } else {
                    ExitPin::Off
                },
                log_keep_days: DEFAULT_LOG_KEEP_DAYS,
                log_file_mib: DEFAULT_LOG_FILE_MIB,
                blocked: profile.presets.blocked_for(profile.agents_enabled),
            },
            projects: ProjectPlan::of(profile, &profile.device.user),
            system_layer: image.system_layer.clone().unwrap_or_default(),
            browser_layer: browser_layer(profile, image),
            browser_fonts: None,
            browser_override: None,
            idle: IdlePolicy::default(),
            journal: if mode == BootMode::Run {
                profile.journal
            } else {
                JournalSettings {
                    on: false,
                    keep: false,
                }
            },
            host_build: None,
            pinned_ports: if mode == BootMode::Run {
                profile.pinned_ports.clone()
            } else {
                Vec::new()
            },
            records: None,
        }
    }

    /// Lightweight plan for a non-KVM `DirectHost` VPS profile (ADR 0032).
    pub fn for_direct_host(profile: &Profile, authorized_key: String, secrets: Vec<SecretVar>) -> Self {
        let d = &profile.device;
        let environment = direct_host_environment(profile);
        Self {
            mode: BootMode::Run,
            name: profile.id.to_string(),
            cpus: profile.resources.cores,
            memory_mib: profile.resources.memory_mib,
            kernel: PathBuf::new(),
            initrd: PathBuf::new(),
            cmdline: String::new(),
            disk: PathBuf::new(),
            disk_serial: d.disk_serial.clone(),
            mac: d.mac,
            midr: None,
            id_caps: None,
            guest: GuestSettings {
                revision: profile.device_revision,
                hostname: d.hostname.clone(),
                user: d.user.clone(),
                authorized_keys: if authorized_key.is_empty() {
                    Vec::new()
                } else {
                    vec![authorized_key]
                },
                machine_id: d.machine_id.clone(),
                fs_uuid: d.fs_uuid.clone(),
                part_uuid: d.part_uuid.clone(),
                timezone: d.timezone.clone(),
                locale: d.locale.clone(),
                environment,
                secrets,
                endpoints: profile.endpoints.clone(),
                accounts: BootAccounts::default(),
            },
            network: NetworkPlan {
                addressing: GuestAddressing::QEMU_USER,
                exit: Exit::System,
                exit_link: false,
                entry: BootEntry::Direct,
                exit_pin: ExitPin::Off,
                log_keep_days: DEFAULT_LOG_KEEP_DAYS,
                log_file_mib: DEFAULT_LOG_FILE_MIB,
                blocked: Vec::new(),
            },
            projects: ProjectPlan::of(profile, &profile.device.user),
            system_layer: PathBuf::new(),
            browser_layer: None,
            browser_fonts: None,
            browser_override: None,
            idle: IdlePolicy::default(),
            journal: JournalSettings {
                on: false,
                keep: false,
            },
            host_build: None,
            pinned_ports: profile.pinned_ports.clone(),
            records: None,
        }
    }
}

/// Determines the `MIDR_EL1` and feature ID register caps to pass to the VMM.
///
/// - On local Apple Silicon (macOS), always returns `Some(...)` (falling back to the neutral
///   Neoverse-N1 cloud CPU when `persona_enabled == false`) so the host's Apple Silicon never leaks.
/// - On remote Linux KVM servers (or non-macOS hosts) with `persona_enabled == false`, returns
///   `(None, None)` so Linux `< 6.15` LTS kernels and `x86_64` servers boot cleanly.
fn cpu_override_for(profile: &Profile) -> (Option<u64>, Option<[u64; 6]>) {
    if profile.persona_enabled {
        let cpu = profile.device.cpu;
        return (Some(cpu.midr()), Some(cpu.features_model().caps.as_array()));
    }
    if profile.location.is_local() && cfg!(target_os = "macos") {
        let neutral = CpuChoice::Model(CpuModelId::NeoverseN1);
        return (
            Some(neutral.midr()),
            Some(neutral.features_model().caps.as_array()),
        );
    }
    (None, None)
}

/// The browser's layer the machine gets: the image's, when the profile has it on.
fn browser_layer(profile: &Profile, image: &BaseImage) -> Option<PathBuf> {
    image.browser_layer.clone().filter(|_| profile.has_browser())
}

/// Session variables for a `DirectHost` VPS profile (no guest image or browser opener).
pub(crate) fn direct_host_environment(profile: &Profile) -> Vec<EnvVar> {
    let mut vars = profile
        .presets
        .environment_for_installed(profile.agents_enabled, profile.harnesses.keys().copied());
    if let Some(gemini) = profile.endpoints.iter().find(|e| e.kind == EndpointKind::Gemini)
        && let Ok(var) = EnvVar::new("GOOGLE_GEMINI_BASE_URL", &gemini.guest_url())
    {
        vars.push(var);
    }
    if profile.agents_enabled {
        vars.extend(harness_environment(profile.harnesses.keys().copied()));
    }
    vars.sort();
    vars.dedup();
    vars
}

/// Every session's variables: the installed harnesses' presets, `BROWSER` when
/// the profile has the browser component enabled, and the installed harnesses'
/// own environment variables.
pub(crate) fn environment(profile: &Profile, _image: &BaseImage) -> Vec<EnvVar> {
    let mut vars = profile
        .presets
        .environment_for_installed(profile.agents_enabled, profile.harnesses.keys().copied());
    if profile.has_browser()
        && let Ok(opener) = EnvVar::new("BROWSER", BROWSER_OPENER)
    {
        vars.push(opener);
    }
    if let Some(gemini) = profile.endpoints.iter().find(|e| e.kind == EndpointKind::Gemini)
        && let Ok(var) = EnvVar::new("GOOGLE_GEMINI_BASE_URL", &gemini.guest_url())
    {
        vars.push(var);
    }
    vars.extend(harness_environment(profile.harnesses.keys().copied()));
    vars.sort();
    vars.dedup();
    vars
}

#[cfg(test)]
#[path = "boot_tests.rs"]
mod tests;
