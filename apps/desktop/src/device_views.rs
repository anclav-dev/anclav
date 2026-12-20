//! A profile's device and resources as the page reads them (mirrors of
//! `web/src/shared/api-types.ts`): their values, the sizes the resources may
//! take, the CPU models offered.

use anclav_domain::{
    CpuChoice, CpuModel, CpuModelId, CustomCpu, Device, Hostname, Locale, Resources, SizeRange, Timezone,
    UserName,
};
use serde::{Deserialize, Serialize};

use crate::error::{Code, CommandError, CommandResult, Field};

/// A catalog key as profiles store it (`neoverse-n1`).
pub fn cpu_key(id: CpuModelId) -> String {
    serde_json::to_value(id)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// `MIDR_EL1` as typed: hex, with or without `0x`.
pub fn parse_midr(text: &str) -> Result<u64, CommandError> {
    let hex = text.trim_start_matches("0x").trim_start_matches("0X");
    u64::from_str_radix(hex, 16).map_err(|_| CommandError::new(Code::Midr).on(Field::Midr))
}

pub fn parse_cpu_key(key: &str) -> Result<CpuModelId, CommandError> {
    serde_json::from_value(serde_json::Value::String(key.to_owned()))
        .map_err(|_| CommandError::new(Code::UnknownCpu))
}

/// What a profile's machine has, for the line the page writes («Neoverse-N1 ·
/// 4 cores · 4 GB» in the person's language).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hardware {
    /// The CPU model's name; empty for an own identity.
    pub cpu: &'static str,
    pub cores: u8,
    pub memory_mib: u32,
}

/// Reports the effective VM CPU (`Neoverse-N1` on ARM64 when custom device
/// identity is off, matching `boot.rs` and `check.rs`; `"x86_64 KVM"` on
/// `x86_64` hosts where ARM64 `MIDR_EL1` models do not apply), plus cores and memory.
pub fn hardware(d: &Device, r: &Resources, persona_enabled: bool) -> Hardware {
    hardware_for_arch(d, r, persona_enabled, cfg!(all(target_arch = "x86_64", not(test))))
}

fn hardware_for_arch(d: &Device, r: &Resources, persona_enabled: bool, is_x86_64: bool) -> Hardware {
    if is_x86_64 {
        return Hardware {
            cpu: "x86_64 KVM",
            cores: r.cores,
            memory_mib: r.memory_mib,
        };
    }
    let effective_cpu = if persona_enabled {
        d.cpu
    } else {
        CpuChoice::Model(CpuModelId::NeoverseN1)
    };
    Hardware {
        cpu: effective_cpu.known_model().map_or("", |m| m.name),
        cores: r.cores,
        memory_mib: r.memory_mib,
    }
}

/// What the host gives a profile's machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourcesView {
    pub cores: u8,
    pub memory_mib: u32,
    pub disk_mib: u32,
}

impl From<Resources> for ResourcesView {
    fn from(r: Resources) -> Self {
        Self {
            cores: r.cores,
            memory_mib: r.memory_mib,
            disk_mib: r.disk_mib,
        }
    }
}

impl From<ResourcesView> for Resources {
    fn from(r: ResourcesView) -> Self {
        Self {
            cores: r.cores,
            memory_mib: r.memory_mib,
            disk_mib: r.disk_mib,
        }
    }
}

/// The sizes a machine may take now, for the lists the page offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SizesView {
    pub max_cores: u8,
    pub min_memory_mib: u32,
    pub max_memory_mib: u32,
    pub comfortable_memory_mib: u32,
    pub min_disk_mib: u32,
    pub comfortable_disk_mib: u32,
    pub max_disk_mib: u32,
    pub recommended: ResourcesView,
}

impl From<SizeRange> for SizesView {
    fn from(r: SizeRange) -> Self {
        Self {
            max_cores: r.max_cores,
            min_memory_mib: r.min_memory_mib,
            max_memory_mib: r.max_memory_mib,
            comfortable_memory_mib: r.comfortable_memory_mib,
            min_disk_mib: r.min_disk_mib,
            comfortable_disk_mib: r.comfortable_disk_mib,
            max_disk_mib: r.max_disk_mib,
            recommended: r.recommended().into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceView {
    pub hostname: String,
    pub user: String,
    /// Catalog key of the CPU model: the one it is, or whose features an own
    /// identity has.
    pub cpu: String,
    /// An own identity (`MIDR_EL1`, «0x413fd0c1»); none for a catalog model.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub midr: Option<String>,
    pub timezone: String,
    pub locale: String,
    pub mac: String,
    pub machine_id: String,
    pub disk_serial: String,
}

fn device_midr_for_arch(cpu: CpuChoice, is_x86_64: bool) -> Option<String> {
    if is_x86_64 {
        return None;
    }
    match cpu {
        CpuChoice::Custom(c) => Some(format!("{:#010x}", c.midr())),
        CpuChoice::Model(_) => None,
    }
}

pub fn device(d: &Device) -> DeviceView {
    DeviceView {
        hostname: d.hostname.as_str().to_owned(),
        user: d.user.as_str().to_owned(),
        cpu: cpu_key(d.cpu.features_model().id),
        midr: device_midr_for_arch(d.cpu, cfg!(target_arch = "x86_64")),
        timezone: d.timezone.as_str().to_owned(),
        locale: d.locale.as_str().to_owned(),
        mac: d.mac.to_string(),
        machine_id: d.machine_id.as_str().to_owned(),
        disk_serial: d.disk_serial.as_str().to_owned(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CpuModelOption {
    pub key: String,
    pub name: &'static str,
    pub seen_in: &'static str,
    /// Its identity (`MIDR_EL1`, «0x413fd0c1»), what an own identity replaces.
    pub midr: String,
}

pub fn cpu_models() -> Vec<CpuModelOption> {
    if cfg!(target_arch = "x86_64") {
        return Vec::new();
    }
    CpuModel::all()
        .iter()
        .map(|m| CpuModelOption {
            key: cpu_key(m.id),
            name: m.name,
            seen_in: m.seen_in,
            midr: format!("{:#010x}", m.midr()),
        })
        .collect()
}

/// The time zones and languages a device can take: what the guest image has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeviceChoices {
    pub zones: Vec<&'static str>,
    pub locales: Vec<&'static str>,
}

pub fn device_choices() -> DeviceChoices {
    DeviceChoices {
        zones: Timezone::known().collect(),
        locales: Locale::known().collect(),
    }
}

/// The fields of the device a person may change; missing ones stay.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceChange {
    pub hostname: Option<String>,
    pub user: Option<String>,
    pub cpu: Option<String>,
    /// An own identity (`MIDR_EL1` in hex) with the features of the profile's
    /// model (or of `cpu`); empty: the model's own identity again.
    pub midr: Option<String>,
    pub timezone: Option<String>,
    pub locale: Option<String>,
}

pub fn apply(change: DeviceChange, mut d: Device) -> CommandResult<Device> {
    if let Some(v) = change.hostname {
        d.hostname = Hostname::try_from(v.trim().to_owned())?;
    }
    if let Some(v) = change.user {
        d.user = UserName::try_from(v.trim().to_owned())?;
    }
    if let Some(v) = change.cpu {
        let model = parse_cpu_key(&v)?;
        d.cpu = match d.cpu {
            // An own identity keeps itself; the model gives the features.
            CpuChoice::Custom(c) if change.midr.is_none() => {
                CpuChoice::Custom(CustomCpu::new(c.midr(), model)?)
            }
            _ => CpuChoice::Model(model),
        };
    }
    if let Some(v) = change.midr {
        let model = d.cpu.features_model().id;
        d.cpu = match v.trim() {
            "" => CpuChoice::Model(model),
            hex => CpuChoice::Custom(CustomCpu::new(parse_midr(hex)?, model)?),
        };
    }
    if let Some(v) = change.timezone {
        d.timezone = Timezone::try_from(v)?;
    }
    if let Some(v) = change.locale {
        d.locale = Locale::try_from(v)?;
    }
    Ok(d)
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    #[test]
    fn x86_64_hardware_and_device_omit_arm64_midr() {
        let mut rng = StdRng::seed_from_u64(42);
        let mut d = Device::generate(&mut rng, "");
        d.cpu = CpuChoice::Custom(
            CustomCpu::new(0x413f_d0c1, CpuModelId::NeoverseN1).expect("custom cpu"),
        );
        let r = Resources::default();

        let x86_hw = hardware_for_arch(&d, &r, false, true);
        assert_eq!(x86_hw.cpu, "x86_64 KVM");
        assert_eq!(device_midr_for_arch(d.cpu, true), None);

        let arm_hw = hardware_for_arch(&d, &r, false, false);
        assert_eq!(arm_hw.cpu, "Neoverse-N1");
        assert_eq!(device_midr_for_arch(d.cpu, false).as_deref(), Some("0x413fd0c1"));
    }
}
