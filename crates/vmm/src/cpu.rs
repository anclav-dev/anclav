//! CPU identity (`MIDR_EL1`) and feature ID cap overrides for `anclav-vmm`.
//!
//! - On macOS (local Apple Silicon), both `midr` and `id_caps` are mandatory so the
//!   host CPU can never leak to the guest.
//! - On Linux KVM, overrides are invoked only when `Some(...)`, allowing Linux `< 6.15`
//!   LTS kernels and `x86_64` servers to boot cleanly when custom device identity is off.

use anclav_vmm_protocol::VmSpec;
use anyhow::{Context, Result};

use crate::krun::Krun;

pub fn apply_overrides(krun: &Krun, spec: &VmSpec) -> Result<()> {
    #[cfg(not(target_arch = "aarch64"))]
    {
        let _ = (krun, spec);
        Ok(())
    }
    #[cfg(target_arch = "aarch64")]
    {
        apply_overrides_with(
            spec,
            cfg!(target_os = "macos"),
            |m| krun.cpu_midr(m),
            |c| krun.cpu_id_caps(c),
        )
    }
}

fn apply_overrides_with(
    spec: &VmSpec,
    require_cpu_identity: bool,
    mut on_midr: impl FnMut(u64) -> Result<()>,
    mut on_id_caps: impl FnMut(&[u64; 6]) -> Result<()>,
) -> Result<()> {
    if require_cpu_identity {
        let midr = spec
            .midr
            .context("VmSpec.midr is required on macOS to hide the host CPU")?;
        let id_caps = spec
            .id_caps
            .context("VmSpec.id_caps is required on macOS to hide the host CPU")?;
        on_midr(midr)?;
        on_id_caps(&id_caps)?;
    } else {
        if let Some(midr) = spec.midr {
            on_midr(midr)?;
        }
        if let Some(id_caps) = spec.id_caps.as_ref() {
            on_id_caps(id_caps)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use anclav_domain::{
        ExitPin, GuestAddressing, Hostname, Locale, MachineId, PublicExit, Timezone, UserName, Uuid,
    };
    use anclav_guest_protocol::{BootMode, GuestDevice};
    use anclav_vmm_protocol::{
        IdlePolicy, JournalSpec, KernelFormat, KernelSpec, NetworkEntrySpec, NetworkSpec, VmSpec,
    };

    use super::apply_overrides_with;

    fn sample_spec(midr: Option<u64>, id_caps: Option<[u64; 6]>) -> VmSpec {
        VmSpec {
            name: "test".into(),
            cpus: 2,
            memory_mib: 1024,
            kernel: KernelSpec {
                path: PathBuf::from("/vmlinuz"),
                format: KernelFormat::Raw,
                initrd: None,
                cmdline: String::new(),
            },
            disks: Vec::new(),
            mac: [0x02, 0, 0, 0, 0, 1],
            midr,
            id_caps,
            boot: BootMode::Run,
            device: GuestDevice {
                revision: 1,
                hostname: Hostname::try_from("dev-1").unwrap(),
                user: UserName::try_from("dev").unwrap(),
                authorized_keys: Vec::new(),
                machine_id: MachineId::try_from("0123456789abcdef0123456789abcdef".to_owned()).unwrap(),
                fs_uuid: Uuid::try_from("01234567-89ab-4def-8123-456789abcdef".to_owned()).unwrap(),
                part_uuid: Uuid::try_from("11234567-89ab-4def-8123-456789abcdef".to_owned()).unwrap(),
                timezone: Timezone::try_from("UTC").unwrap(),
                locale: Locale::try_from("en_US.UTF-8").unwrap(),
            },
            network: NetworkSpec {
                exit: PublicExit::None,
                exit_link: false,
                entry: NetworkEntrySpec::Direct,
                exit_pin: ExitPin::Off,
                addressing: GuestAddressing::QEMU_USER,
                log_keep_days: 7,
                log_file_mib: 5,
                blocked: Vec::new(),
            },
            projects: Vec::new(),
            host_markers: Vec::new(),
            environment: Vec::new(),
            endpoints: Vec::new(),
            idle: IdlePolicy::default(),
            journal: JournalSpec::default(),
            host_build: None,
            host_build_relay: None,
            pinned_ports: Vec::new(),
            accounts: anclav_domain::BootAccounts::default(),
            records: None,
        }
    }

    #[test]
    fn macos_requires_both_midr_and_id_caps() {
        let missing_both = sample_spec(None, None);
        let err = apply_overrides_with(&missing_both, true, |_| Ok(()), |_| Ok(())).unwrap_err();
        assert!(err.to_string().contains("midr"), "{err}");

        let missing_caps = sample_spec(Some(0x413f_d0c1), None);
        let err = apply_overrides_with(&missing_caps, true, |_| Ok(()), |_| Ok(())).unwrap_err();
        assert!(err.to_string().contains("id_caps"), "{err}");

        let present = sample_spec(Some(0x413f_d0c1), Some([1, 2, 3, 4, 5, 6]));
        let mut got_midr = None;
        let mut got_caps = None;
        apply_overrides_with(
            &present,
            true,
            |m| {
                got_midr = Some(m);
                Ok(())
            },
            |c| {
                got_caps = Some(*c);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(got_midr, Some(0x413f_d0c1));
        assert_eq!(got_caps, Some([1, 2, 3, 4, 5, 6]));
    }

    #[test]
    fn linux_skips_cpu_overrides_when_none_and_applies_when_some() {
        let neutral = sample_spec(None, None);
        let mut midr_calls = 0usize;
        let mut caps_calls = 0usize;
        apply_overrides_with(
            &neutral,
            false,
            |_| {
                midr_calls += 1;
                Ok(())
            },
            |_| {
                caps_calls += 1;
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(midr_calls, 0);
        assert_eq!(caps_calls, 0);

        let custom = sample_spec(Some(0x481f_d010), Some([9, 8, 7, 6, 5, 4]));
        let mut got_midr = None;
        let mut got_caps = None;
        apply_overrides_with(
            &custom,
            false,
            |m| {
                got_midr = Some(m);
                Ok(())
            },
            |c| {
                got_caps = Some(*c);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(got_midr, Some(0x481f_d010));
        assert_eq!(got_caps, Some([9, 8, 7, 6, 5, 4]));
    }
}
