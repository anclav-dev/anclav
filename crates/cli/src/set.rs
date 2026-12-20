//! `anclav set` and `anclav cpus`: updating a profile's device, resources,
//! exit, and telemetry presets.

use anclav_app::MachineRuntime;
use anclav_domain::{
    CpuChoice, CpuModel, CpuModelId, CustomCpu, DiskSerial, Exit, ExitPin, Hostname, Locale, MachineId,
    ProfileColor, ProfileIcon, ProfileId, PublicExit, Timezone, UserName, parse_size_mib, parse_tags_csv,
};
use anyhow::Result;
use clap::ValueEnum;
use rand::rng;

use crate::ctx::Ctx;
use crate::exit_arg::ExitArgs;
use crate::presets_arg::PresetArgs;
use crate::server::OnOff;
use crate::show::{exit_pin_label, show};

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExitPinMode {
    Off,
    Country,
    Ip,
}

impl ExitPinMode {
    const fn into_exit_pin(self) -> ExitPin {
        match self {
            Self::Off => ExitPin::Off,
            Self::Country => ExitPin::Country { expected: None },
            Self::Ip => ExitPin::Ip { expected: None },
        }
    }
}

#[derive(clap::Args)]
pub(crate) struct SetArgs {
    pub(crate) id: String,
    #[arg(long)]
    hostname: Option<String>,
    #[arg(long)]
    user: Option<String>,
    /// A catalog model (`anclav cpus` lists them).
    #[arg(long, value_parser = parse_cpu)]
    cpu: Option<CpuModelId>,
    /// An own CPU identity (`MIDR_EL1`, e.g. 0x413fd0c1) with the features of the
    /// profile's model (or of --cpu).
    #[arg(long, value_parser = parse_midr)]
    midr: Option<u64>,
    #[arg(long)]
    cores: Option<u8>,
    /// With a unit, to the MiB: --memory 1.5G, --disk 70000M. A disk that exists only grows.
    #[arg(long, value_parser = parse_size_mib)]
    memory: Option<u32>,
    #[arg(long, value_parser = parse_size_mib)]
    disk: Option<u32>,
    #[arg(long)]
    timezone: Option<String>,
    #[arg(long)]
    locale: Option<String>,
    /// e.g. 52:54:00:12:34:56
    #[arg(long)]
    mac: Option<String>,
    /// 32 lowercase hex digits
    #[arg(long)]
    machine_id: Option<String>,
    #[arg(long)]
    disk_serial: Option<String>,
    /// Another machine: names, cloud CPU and ids drawn (own MIDR, zone, language stay).
    #[arg(long)]
    new_device: bool,
    #[command(flatten)]
    exit: ExitArgs,
    /// Fail-closed exit lock: pause network if the observed exit IP or country changes.
    #[arg(long, value_enum)]
    pub(crate) exit_pin: Option<ExitPinMode>,
    /// Optional isolated device-identity module (`on` or `off`); applied on the next start.
    #[arg(long, value_enum)]
    pub(crate) persona: Option<OnOff>,
    /// Optional AI agents module (`on` or `off`); hides or reveals agent UI surfaces.
    #[arg(long, value_enum)]
    pub(crate) agents: Option<OnOff>,
    /// Optional per-profile encrypted credentials Vault module (`on` or `off`).
    #[arg(long, value_enum)]
    pub(crate) vault: Option<OnOff>,
    /// Custom icon for this profile (`box` resets to default).
    #[arg(long, value_parser = parse_icon)]
    pub(crate) icon: Option<ProfileIcon>,
    /// Custom tint colour for the profile icon (`default` resets to default).
    #[arg(long, value_parser = parse_color)]
    pub(crate) color: Option<ProfileColor>,
    /// Optional notes for this profile (max 2 000 characters; empty clears).
    #[arg(long, conflicts_with = "clear_notes")]
    pub(crate) notes: Option<String>,
    /// Clear this profile's notes.
    #[arg(long)]
    pub(crate) clear_notes: bool,
    /// Comma-separated tags for this profile (e.g. "work,rust"; empty clears).
    #[arg(long, conflicts_with = "clear_tags")]
    pub(crate) tags: Option<String>,
    /// Clear all tags on this profile.
    #[arg(long)]
    pub(crate) clear_tags: bool,
    #[command(flatten)]
    presets: PresetArgs,
}

fn cpu_key(id: CpuModelId) -> String {
    serde_json::to_value(id)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn parse_cpu(s: &str) -> Result<CpuModelId, String> {
    serde_json::from_value(serde_json::Value::String(s.to_owned())).map_err(|_| {
        let keys: Vec<String> = CpuModel::all().iter().map(|m| cpu_key(m.id)).collect();
        format!("one of: {}", keys.join(", "))
    })
}

fn parse_midr(s: &str) -> Result<u64, String> {
    u64::from_str_radix(s.trim_start_matches("0x"), 16).map_err(|e| format!("hex MIDR: {e}"))
}

fn parse_icon(s: &str) -> Result<ProfileIcon, String> {
    s.parse::<ProfileIcon>().map_err(|_| {
        let keys: Vec<&str> = ProfileIcon::ALL.iter().map(|i| i.as_str()).collect();
        format!("one of: {}", keys.join(", "))
    })
}

fn parse_color(s: &str) -> Result<ProfileColor, String> {
    s.parse::<ProfileColor>().map_err(|_| {
        let keys: Vec<&str> = ProfileColor::ALL.iter().map(|c| c.as_str()).collect();
        format!("one of: {}", keys.join(", "))
    })
}

pub(crate) fn list_cpus() {
    for m in CpuModel::all() {
        println!(
            "{:<14} {:<16} {:<10} MIDR {:#x}  {}",
            cpu_key(m.id),
            m.name,
            m.vendor,
            m.midr(),
            m.seen_in
        );
    }
}

/// Sets the exit `args` name, if any, on `profile`; an SSH exit's host key is
/// probed from where its tunnel will connect.
fn set_exit(ctx: &Ctx, args: &ExitArgs, profile: &anclav_domain::Profile) -> Result<()> {
    let saved_proxy = args.saved_proxy()?;
    // The exit now, with its secrets: an exit through a saved server may keep
    // its key, and an SSH exit's key line goes from its server once replaced.
    let old_ssh = matches!(profile.exit, PublicExit::Ssh(_));
    let saved = if args.names_an_exit() && (old_ssh || args.wants_saved_server()) {
        ctx.prepare_secrets();
        ctx.snapshot_ssh_exit(&profile.id).unwrap_or(Exit::None)
    } else {
        Exit::None
    };
    // A proxy of the list: the profile uses it (not a copy).
    if let Some(id) = saved_proxy {
        ctx.profile_service()
            .set_saved_exit(&profile.id, &id, &ctx.proxies)?;
        // One out of reach keeps its line until the person removes it.
        let _ = ctx.servers_service().retire_exit_key(&saved, &Exit::None);
        return Ok(());
    }
    let for_profile = crate::exit_arg::ssh::ForProfile {
        exit_for: if profile.location.is_local() {
            anclav_app::ExitFor::ThisComputer
        } else {
            anclav_app::ExitFor::Server
        },
        current: &saved,
    };
    let whose = crate::exit_arg::ssh::ProbeFor::Profile(Box::new(profile.clone()));
    if let Some(exit) = args.exit_for(ctx, &profile.exit, for_profile, whose)? {
        ctx.prepare_secrets();
        ctx.profile_service().set_exit(&profile.id, &exit)?;
        // One out of reach keeps its line until the person removes it.
        let _ = ctx.servers_service().retire_exit_key(&saved, &exit);
    }
    Ok(())
}

pub(crate) fn run(ctx: &Ctx, a: SetArgs) -> Result<()> {
    let svc = ctx.profile_service();
    let pid = ProfileId::try_from(a.id.as_str())?;
    let changes = a.presets.changes();
    if !changes.is_empty() {
        svc.change_presets(&pid, &changes)?;
    }
    let profile = svc.get(&pid)?;
    let mut d = profile.device.clone();
    if a.new_device {
        d = svc.renewed(&d, &mut rng());
    }
    if let Some(v) = a.mac {
        d.mac = v.parse()?;
    }
    if let Some(v) = a.machine_id {
        d.machine_id = MachineId::try_from(v)?;
    }
    if let Some(v) = a.disk_serial {
        d.disk_serial = DiskSerial::try_from(v)?;
    }
    if let Some(v) = a.hostname {
        d.hostname = Hostname::try_from(v)?;
    }
    if let Some(v) = a.user {
        d.user = UserName::try_from(v)?;
    }
    if let Some(v) = a.timezone {
        d.timezone = Timezone::try_from(v)?;
    }
    if let Some(v) = a.locale {
        d.locale = Locale::try_from(v)?;
    }
    if let Some(id) = a.cpu {
        d.cpu = CpuChoice::Model(id);
    }
    if let Some(midr) = a.midr {
        d.cpu = CpuChoice::Custom(CustomCpu::new(midr, d.cpu.features_model().id)?);
    }
    let mut r = profile.resources;
    r.cores = a.cores.unwrap_or(r.cores);
    r.memory_mib = a.memory.unwrap_or(r.memory_mib);
    r.disk_mib = a.disk.unwrap_or(r.disk_mib);
    if r != profile.resources {
        svc.update_resources(&pid, r)?;
        for warning in svc.resource_warnings(&r) {
            println!("WARNING: {warning}");
        }
    }
    set_exit(ctx, &a.exit, &profile)?;
    if let Some(mode) = a.exit_pin {
        let updated = svc.set_exit_pin(&pid, mode.into_exit_pin())?;
        ctx.prepare_secrets_for_profile(&profile);
        ctx.runtime
            .set_exit_pin(&pid, &updated.exit_pin)
            .map_err(anyhow::Error::from_boxed)?;
    }
    if let Some(state) = a.persona {
        svc.set_persona_enabled(&pid, matches!(state, OnOff::On))?;
    }
    if let Some(state) = a.agents {
        svc.set_agents_enabled(&pid, matches!(state, OnOff::On))?;
    }
    if let Some(state) = a.vault {
        svc.set_vault_enabled(&pid, matches!(state, OnOff::On))?;
    }
    if a.icon.is_some() || a.color.is_some() {
        let next_icon = a.icon.or(profile.icon);
        let next_color = a.color.or(profile.color);
        svc.set_appearance(&pid, next_icon, next_color)?;
    }
    if a.notes.is_some() || a.clear_notes || a.tags.is_some() || a.clear_tags {
        let next_notes = if a.clear_notes {
            None
        } else if a.notes.is_some() {
            a.notes
        } else {
            profile.notes.clone()
        };
        let next_tags = if a.clear_tags {
            Vec::new()
        } else if let Some(raw) = a.tags {
            parse_tags_csv(&raw)?
        } else {
            profile.tags.clone()
        };
        svc.set_notes_and_tags(&pid, next_notes.as_deref(), &next_tags)?;
    }
    let saved = svc.update_device(&pid, d, &anclav_runtime_krun::HostMarkers)?;
    show(&saved.profile);
    if a.exit_pin.is_some() && saved.profile.exit_pin.is_off() {
        println!("  exit pin    {}", exit_pin_label(&saved.profile.exit_pin));
    }
    for finding in &saved.names_host {
        println!("WARNING: {finding}: the device's host name or user is this computer's");
    }
    Ok(())
}

#[cfg(test)]
#[path = "set_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "set_remote_tests.rs"]
mod remote_tests;
