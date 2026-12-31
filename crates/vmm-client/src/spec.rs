//! A use case's boot plan as the VMM's spec.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use anclav_app::{BootEntry, BootMode, BootPlan, EnabledToolPlan, HostBuildPlan, IdlePolicy, ProjectPlan};
use anclav_domain::{Arch, BootAccounts, EntryConfig, EntryRoute, IMAGE_MANIFEST};
use anclav_guest_protocol::GuestDevice;
use anclav_vmm_protocol::{
    BlockedName, DiskSpec, EnabledToolSpec, HostBuildSpec, JournalSpec, KernelFormat, KernelSpec,
    NetworkEntrySpec, NetworkSpec, ProjectSpec, VmSpec,
};

const ELF_MAGIC: [u8; 4] = *b"\x7fELF";
const ARM64_IMAGE_MAGIC: [u8; 4] = *b"ARM\x64";
const EM_X86_64: u16 = 62;
const EM_AARCH64: u16 = 183;

/// Maps target CPU architecture to the libkrun kernel format.
pub const fn kernel_format_for_arch(arch: Arch) -> KernelFormat {
    match arch {
        Arch::X86_64 => KernelFormat::Elf,
        Arch::Arm64 => KernelFormat::Raw,
    }
}

/// Architecture of the local host running this binary.
pub const fn host_arch() -> Arch {
    if cfg!(target_arch = "x86_64") {
        Arch::X86_64
    } else {
        Arch::Arm64
    }
}

/// Detects the guest image's target CPU architecture from its kernel binary
/// header, sibling `manifest.json`, or `cmdline` `BOOT_IMAGE=` token.
pub fn detect_image_arch(plan: &BootPlan) -> Option<Arch> {
    detect_kernel_file_arch(&plan.kernel)
        .or_else(|| detect_manifest_arch(&plan.kernel))
        .or_else(|| detect_arch_hint(&plan.cmdline))
}

fn detect_kernel_file_arch(kernel: &Path) -> Option<Arch> {
    let mut file = File::open(kernel).ok()?;
    let mut header = [0u8; 64];
    let n = file.read(&mut header).ok()?;
    if n >= 20 && header[0..4] == ELF_MAGIC {
        let machine = u16::from_le_bytes([header[18], header[19]]);
        return match machine {
            EM_X86_64 => Some(Arch::X86_64),
            EM_AARCH64 => Some(Arch::Arm64),
            _ => None,
        };
    }
    if n >= 60 && header[56..60] == ARM64_IMAGE_MAGIC {
        return Some(Arch::Arm64);
    }
    None
}

fn detect_manifest_arch(kernel: &Path) -> Option<Arch> {
    let manifest_path = kernel.parent()?.join(IMAGE_MANIFEST);
    let raw = std::fs::read_to_string(manifest_path).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    if let Some(rel) = val.get("kernel_release").and_then(serde_json::Value::as_str)
        && let Some(arch) = detect_arch_hint(rel)
    {
        return Some(arch);
    }
    match val.get("kernel_format").and_then(serde_json::Value::as_str) {
        Some("elf") => Some(Arch::X86_64),
        Some("raw") => Some(Arch::Arm64),
        _ => None,
    }
}

fn detect_arch_hint(text: &str) -> Option<Arch> {
    let lower = text.to_ascii_lowercase();
    let has_x86 = lower.contains("amd64") || lower.contains("x86_64");
    let has_arm = lower.contains("arm64") || lower.contains("aarch64");
    match (has_x86, has_arm) {
        (true, false) => Some(Arch::X86_64),
        (false, true) => Some(Arch::Arm64),
        _ => None,
    }
}

fn entry_spec(entry: &BootEntry) -> NetworkEntrySpec {
    match entry {
        BootEntry::Direct => NetworkEntrySpec::Direct,
        BootEntry::Http(p) => {
            let (EntryRoute::Proxy { proxy, .. }, _) = EntryConfig::Http(p.clone()).split() else {
                unreachable!()
            };
            NetworkEntrySpec::Http(proxy)
        }
        BootEntry::Socks5(p) => {
            let (EntryRoute::Proxy { proxy, .. }, _) = EntryConfig::Socks5(p.clone()).split() else {
                unreachable!()
            };
            NetworkEntrySpec::Socks5(proxy)
        }
        BootEntry::Tor { port, isolation } => NetworkEntrySpec::Tor {
            port: *port,
            isolation: isolation.clone(),
        },
        BootEntry::UnixSocks5 { socket, server } => NetworkEntrySpec::UnixSocks5 {
            path: socket.clone(),
            server: server.clone(),
        },
        BootEntry::WireGuard(w) => {
            let (EntryRoute::WireGuard(pub_wg), _) = EntryConfig::WireGuard(w.clone()).split() else {
                unreachable!()
            };
            NetworkEntrySpec::WireGuard(pub_wg)
        }
    }
}

/// `host_markers`: what names the person on the computer the VMM runs on
/// (see [`VmSpec::host_markers`]). Derives `KernelFormat` from the image's
/// detected architecture, falling back to the local host architecture.
pub fn vm_spec(plan: &BootPlan, host_markers: Vec<String>) -> VmSpec {
    let arch = detect_image_arch(plan).unwrap_or_else(host_arch);
    vm_spec_for_arch(plan, host_markers, arch)
}

/// Builds a [`VmSpec`] with [`KernelFormat`] derived strictly from `arch`
/// (`Arch::X86_64` -> `Elf`, `Arch::Arm64` -> `Raw`, never host `cfg!(target_arch)`).
pub fn vm_spec_for_arch(plan: &BootPlan, host_markers: Vec<String>, arch: Arch) -> VmSpec {
    let g = &plan.guest;
    VmSpec {
        name: plan.name.clone(),
        cpus: plan.cpus,
        memory_mib: plan.memory_mib,
        kernel: KernelSpec {
            path: plan.kernel.clone(),
            format: kernel_format_for_arch(arch),
            initrd: Some(plan.initrd.clone()),
            cmdline: plan.cmdline.clone(),
        },
        disks: disks(plan),
        mac: plan.mac.octets(),
        midr: plan.midr,
        id_caps: plan.id_caps,
        boot: match plan.mode {
            BootMode::Provision => anclav_guest_protocol::BootMode::Provision,
            BootMode::Run => anclav_guest_protocol::BootMode::Run,
        },
        device: GuestDevice {
            revision: g.revision,
            hostname: g.hostname.clone(),
            user: g.user.clone(),
            authorized_keys: g.authorized_keys.clone(),
            machine_id: g.machine_id.clone(),
            fs_uuid: g.fs_uuid.clone(),
            part_uuid: g.part_uuid.clone(),
            timezone: g.timezone.clone(),
            locale: g.locale.clone(),
        },
        network: NetworkSpec {
            exit: plan.network.exit.public(),
            exit_link: plan.network.exit_link,
            entry: entry_spec(&plan.network.entry),
            exit_pin: plan.network.exit_pin.clone(),
            addressing: plan.network.addressing,
            log_keep_days: plan.network.log_keep_days,
            log_file_mib: plan.network.log_file_mib,
            blocked: plan
                .network
                .blocked
                .iter()
                .map(|(host, by)| BlockedName {
                    name: host.to_string(),
                    preset: by.preset().map(str::to_owned),
                })
                .collect(),
        },
        projects: projects(&plan.projects),
        host_markers,
        environment: g.environment.clone(),
        endpoints: g.endpoints.clone(),
        idle: idle(plan.idle),
        journal: JournalSpec {
            on: plan.journal.on,
            keep: plan.journal.keep,
        },
        host_build: if plan.mode == BootMode::Run {
            plan.host_build.as_ref().map(host_build_spec)
        } else {
            None
        },
        host_build_relay: None,
        pinned_ports: if plan.mode == BootMode::Run {
            plan.pinned_ports.clone()
        } else {
            Vec::new()
        },
        records: plan.records.clone(),
        accounts: if plan.mode == BootMode::Run {
            g.accounts.clone()
        } else {
            BootAccounts::default()
        },
    }
}

pub fn enabled_tools(tools: &[EnabledToolPlan]) -> Vec<EnabledToolSpec> {
    tools
        .iter()
        .map(|tool| EnabledToolSpec {
            id: tool.id.clone(),
            name: tool.name.clone(),
            program_path: tool.program_path.clone(),
        })
        .collect()
}

pub fn host_build_spec(hb: &HostBuildPlan) -> HostBuildSpec {
    HostBuildSpec {
        enabled: hb.enabled,
        mode: hb.mode,
        profile_id: hb.profile_id.clone(),
        enabled_tools: enabled_tools(&hb.enabled_tools),
        read_roots: hb.read_roots.clone(),
        permissions_path: hb.permissions_path.clone(),
        projects: hb.projects.clone(),
        trust_store_path: hb.trust_store_path.clone(),
        anclav_home: hb.anclav_home.clone(),
        scratch_root: hb.scratch_root.clone(),
        host_home: hb.host_home.clone(),
        host_username: hb.host_username.clone(),
        host_hostname: hb.host_hostname.clone(),
        extra_readonly_roots: hb.extra_readonly_roots.clone(),
        developer_dir: hb.developer_dir.clone(),
        cargo_home_readonly: hb.cargo_home_readonly.clone(),
        rustup_home_readonly: hb.rustup_home_readonly.clone(),
        tool_search_path: hb.tool_search_path.clone(),
        // The developer directory, `xcrun` and rustup's programs only.
        tool_dirs: Vec::new(),
    }
}

pub fn idle(policy: IdlePolicy) -> anclav_vmm_protocol::IdlePolicy {
    let ms = |d: Option<std::time::Duration>| d.map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
    anclav_vmm_protocol::IdlePolicy {
        reclaim_after_ms: ms(policy.give_back_after),
        stop_after_ms: ms(policy.stop_after),
        keep_awake: policy.keep_awake,
        browser_sleep_after_ms: ms(policy.browser_sleep_after),
    }
}

/// The machine's own disk, the system layer second and the browser's layer third
/// (the guest finds the layers by these places, ADR 0012), then the person's
/// fonts for the system the browser claims (found by what it is, ADR 0013), all
/// but the first read-only, each with a serial of the profile's own.
fn disks(plan: &BootPlan) -> Vec<DiskSpec> {
    let root = DiskSpec {
        serial: plan.disk_serial.as_str().to_owned(),
        path: plan.disk.clone(),
        read_only: false,
    };
    let system = DiskSpec {
        serial: plan.disk_serial.for_layer(&plan.name, "system").as_str().to_owned(),
        path: plan.system_layer.clone(),
        read_only: true,
    };
    let browser = plan.browser_layer.as_ref().map(|path| DiskSpec {
        serial: plan.disk_serial.for_layer(&plan.name, "browser").as_str().to_owned(),
        path: path.clone(),
        read_only: true,
    });
    let fonts = plan.browser_fonts.as_ref().map(|path| DiskSpec {
        serial: plan.disk_serial.for_layer(&plan.name, "fonts").as_str().to_owned(),
        path: path.clone(),
        read_only: true,
    });
    let browser_override = plan.browser_override.as_ref().map(|path| DiskSpec {
        serial: plan.disk_serial.for_layer(&plan.name, "override").as_str().to_owned(),
        path: path.clone(),
        read_only: true,
    });
    [root, system]
        .into_iter()
        .chain(browser)
        .chain(fonts)
        .chain(browser_override)
        .collect()
}

pub fn projects(plans: &[ProjectPlan]) -> Vec<ProjectSpec> {
    plans
        .iter()
        .map(|p| ProjectSpec {
            name: p.project.name.to_string(),
            host_path: p.project.host_path.clone(),
            guest_path: p.guest_path.clone(),
            ignore: p.project.ignore.clone(),
            binding: p.project.binding.clone(),
            allow_private_keys: p.project.allow_private_keys,
            limits: p.project.limits,
            keep_git_identity: p.project.keep_git_identity,
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "unit tests fail by panicking")]
mod tests {
    use super::*;

    #[test]
    fn kernel_format_matches_target_arch_not_host_arch() {
        assert_eq!(kernel_format_for_arch(Arch::X86_64), KernelFormat::Elf);
        assert_eq!(kernel_format_for_arch(Arch::Arm64), KernelFormat::Raw);
    }

    #[test]
    fn detect_kernel_file_arch_reads_elf_and_arm64_headers() {
        let dir = tempfile::tempdir().unwrap();

        let x86_kernel = dir.path().join("vmlinuz-x86");
        let mut elf = [0u8; 64];
        elf[0..4].copy_from_slice(&ELF_MAGIC);
        elf[18..20].copy_from_slice(&EM_X86_64.to_le_bytes());
        std::fs::write(&x86_kernel, elf).unwrap();
        assert_eq!(detect_kernel_file_arch(&x86_kernel), Some(Arch::X86_64));

        let arm_kernel = dir.path().join("vmlinuz-arm64");
        let mut raw = [0u8; 64];
        raw[56..60].copy_from_slice(&ARM64_IMAGE_MAGIC);
        std::fs::write(&arm_kernel, raw).unwrap();
        assert_eq!(detect_kernel_file_arch(&arm_kernel), Some(Arch::Arm64));

        let manifest_dir = dir.path().join("img-manifest");
        std::fs::create_dir_all(&manifest_dir).unwrap();
        std::fs::write(
            manifest_dir.join(IMAGE_MANIFEST),
            r#"{"kernel_release":"6.12.1-deb13-amd64","kernel_format":"elf"}"#,
        )
        .unwrap();
        assert_eq!(
            detect_manifest_arch(&manifest_dir.join("vmlinuz")),
            Some(Arch::X86_64)
        );
        assert_eq!(
            detect_arch_hint("BOOT_IMAGE=/boot/vmlinuz-6.12.117+deb13-cloud-arm64 root=UUID=1"),
            Some(Arch::Arm64)
        );
        assert_eq!(
            detect_arch_hint("BOOT_IMAGE=/boot/vmlinuz-6.12.117+deb13-cloud-amd64 root=UUID=1"),
            Some(Arch::X86_64)
        );
    }
}
