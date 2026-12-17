//! The isolated device identity of a profile: everything the guest can learn about "its" machine.
//! It is drawn once when the profile is made and stays the same on every start.

use rand::Rng;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::cpu::{CpuChoice, CpuModelId};
use crate::ids::{DiskSerial, MacAddr, MachineId, Uuid};
use crate::names::{Hostname, Locale, Timezone, UserName};

#[derive(Debug, Error, PartialEq, Eq)]
pub enum DeviceError {
    #[error("{0} is not a time zone of the time zone database (such as Europe/Berlin or UTC)")]
    Timezone(String),
    #[error("{0} is not a language setting the machine has (such as en_US.UTF-8)")]
    Locale(String),
    #[error("only a Direct VPS profile may run as root")]
    RootUser,
}

/// The catalog's cores that cloud servers carry: a new device is a cloud VM.
const CLOUD_CPUS: [CpuModelId; 4] = [
    CpuModelId::NeoverseN1,
    CpuModelId::CortexA72,
    CpuModelId::ThunderX2,
    CpuModelId::Kunpeng920,
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub hostname: Hostname,
    pub user: UserName,
    pub cpu: CpuChoice,
    pub mac: MacAddr,
    pub timezone: Timezone,
    pub locale: Locale,
    /// Identifiers nobody edits by hand but every profile must own.
    pub machine_id: MachineId,
    pub disk_serial: DiskSerial,
    pub fs_uuid: Uuid,
    pub part_uuid: Uuid,
}

/// What ssh reaches a machine as: its host name, its user and its machine-id
/// (which names its host keys). A running machine keeps the one it booted with
/// until it restarts, whatever the profile says meanwhile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub hostname: Hostname,
    pub user: UserName,
    pub machine_id: MachineId,
}

impl Device {
    /// The identity a machine booted with this device answers to.
    pub fn identity(&self) -> Identity {
        Identity {
            hostname: self.hostname.clone(),
            user: self.user.clone(),
            machine_id: self.machine_id.clone(),
        }
    }

    /// A new device that looks like an ordinary arm64 cloud VM: UTC, `en_US`, its own ids.
    /// Its user is never `host_user`, the person's login name on this computer.
    pub fn generate(rng: &mut impl Rng, host_user: &str) -> Self {
        Self {
            hostname: crate::naming::hostname(rng),
            user: crate::naming::user(rng, host_user),
            cpu: CpuChoice::Model(CpuModelId::NeoverseN1),
            mac: MacAddr::generate(rng),
            timezone: Timezone::try_from("UTC").unwrap_or_else(|_| unreachable!()),
            locale: Locale::try_from("en_US.UTF-8").unwrap_or_else(|_| unreachable!()),
            machine_id: MachineId::generate(rng),
            disk_serial: DiskSerial::generate(rng),
            fs_uuid: Uuid::generate(rng),
            part_uuid: Uuid::generate(rng),
        }
    }

    /// Another machine for whatever saw this one («New device»): new names, a
    /// cloud server's CPU, new identifiers. The time zone and the language stay:
    /// they follow the person and the exit, not the machine. An own CPU
    /// identity is the person's choice and stays with its features.
    #[must_use]
    pub fn renewed(&self, rng: &mut impl Rng, host_user: &str) -> Self {
        let cpu = match self.cpu {
            CpuChoice::Custom(c) => CpuChoice::Custom(c),
            CpuChoice::Model(_) => CpuChoice::Model(CLOUD_CPUS[rng.random_range(0..CLOUD_CPUS.len())]),
        };
        Self {
            cpu,
            timezone: self.timezone.clone(),
            locale: self.locale.clone(),
            ..Self::generate(rng, host_user)
        }
    }

    /// Checks that its user may run the profile: root only on a Direct VPS
    /// (`direct_host`), where it is the server's own login (ADR 0032).
    pub fn validate_user(&self, direct_host: bool) -> Result<(), DeviceError> {
        if self.user.is_root() && !direct_host {
            return Err(DeviceError::RootUser);
        }
        Ok(())
    }

    /// Checks that the time zone and the language exist.
    pub fn validate(&self) -> Result<(), DeviceError> {
        if !self.locale.is_known() {
            return Err(DeviceError::Locale(self.locale.as_str().to_owned()));
        }
        if !self.timezone.is_known() {
            return Err(DeviceError::Timezone(self.timezone.as_str().to_owned()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    #[test]
    fn generated_device_is_valid_and_survives_a_round_trip() {
        let d = Device::generate(&mut StdRng::seed_from_u64(3), "");
        assert_eq!(d.validate(), Ok(()));
        let json = serde_json::to_string(&d).unwrap();
        assert_eq!(serde_json::from_str::<Device>(&json).unwrap(), d);
    }

    #[test]
    fn two_profiles_never_share_identifiers() {
        let mut rng = StdRng::seed_from_u64(4);
        let a = Device::generate(&mut rng, "");
        let b = Device::generate(&mut rng, "");
        assert_ne!(a.machine_id, b.machine_id);
        assert_ne!(a.mac, b.mac);
        assert_ne!(a.fs_uuid, b.fs_uuid);
        assert_ne!(a.part_uuid, b.part_uuid);
        assert_ne!(a.disk_serial, b.disk_serial);
    }

    #[test]
    fn a_new_device_changes_names_cpu_and_ids_and_keeps_place_and_an_own_cpu() {
        let mut rng = StdRng::seed_from_u64(8);
        let mut a = Device::generate(&mut rng, "");
        a.timezone = Timezone::try_from("Europe/Berlin").unwrap();
        a.locale = Locale::try_from("de_DE.UTF-8").unwrap();
        let b = a.renewed(&mut rng, "");
        assert_eq!(b.validate(), Ok(()));
        assert_ne!(a.hostname, b.hostname);
        assert_ne!(a.user, b.user);
        assert_ne!(a.machine_id, b.machine_id);
        assert_ne!(a.mac, b.mac);
        assert_ne!(a.disk_serial, b.disk_serial);
        assert_ne!((&a.fs_uuid, &a.part_uuid), (&b.fs_uuid, &b.part_uuid));
        assert_eq!((&a.timezone, &a.locale), (&b.timezone, &b.locale));
        let cpus: std::collections::BTreeSet<u64> =
            (0..40).map(|_| a.renewed(&mut rng, "").cpu.midr()).collect();
        assert_eq!(cpus.len(), CLOUD_CPUS.len(), "every cloud core is drawn");
        let own = CpuChoice::Custom(crate::cpu::CustomCpu::new(0x410f_d0c1, CpuModelId::CortexA76).unwrap());
        let c = Device { cpu: own, ..a };
        assert_eq!(c.renewed(&mut rng, "").cpu, own);
    }

    #[test]
    fn an_unknown_time_zone_or_language_is_rejected() {
        let mut d = Device::generate(&mut StdRng::seed_from_u64(5), "");
        d.timezone = Timezone::try_from("Mars/Phobos").unwrap();
        assert_eq!(d.validate(), Err(DeviceError::Timezone("Mars/Phobos".into())));
        d.locale = Locale::try_from("xx_XX.UTF-8").unwrap();
        assert_eq!(d.validate(), Err(DeviceError::Locale("xx_XX.UTF-8".into())));
    }
}
