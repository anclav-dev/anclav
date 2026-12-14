//! A use case's boot plan as the VMM's spec.

use anclav_app::{BootEntry, BootMode, BootPlan, HostBuildPlan, IdlePolicy, ProjectPlan};
use anclav_domain::{EntryConfig, EntryRoute};
use anclav_guest_protocol::GuestDevice;
use anclav_vmm_protocol::{
    BlockedName, DiskSpec, HostBuildSpec, JournalSpec, KernelFormat, KernelSpec, NetworkEntrySpec,
    NetworkSpec, ProjectSpec, VmSpec,
};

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
        BootEntry::UnixSocks5(path) => NetworkEntrySpec::UnixSocks5 { path: path.clone() },
        BootEntry::WireGuard(w) => {
            let (EntryRoute::WireGuard(pub_wg), _) = EntryConfig::WireGuard(w.clone()).split() else {
                unreachable!()
            };
            NetworkEntrySpec::WireGuard(pub_wg)
        }
    }
}

/// `host_markers`: what names the person on the computer the VMM runs on
/// (see [`VmSpec::host_markers`]).
pub fn vm_spec(plan: &BootPlan, host_markers: Vec<String>) -> VmSpec {
    let g = &plan.guest;
    VmSpec {
        name: plan.name.clone(),
        cpus: plan.cpus,
        memory_mib: plan.memory_mib,
        kernel: KernelSpec {
            path: plan.kernel.clone(),
            format: if cfg!(target_arch = "x86_64") {
                KernelFormat::Elf
            } else {
                KernelFormat::Raw
            },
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
            entry: entry_spec(&plan.network.entry),
            exit_pin: plan.network.exit_pin.clone(),
            addressing: plan.network.addressing,
            log_keep_days: plan.network.log_keep_days,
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
        pinned_ports: if plan.mode == BootMode::Run {
            plan.pinned_ports.clone()
        } else {
            Vec::new()
        },
    }
}

fn host_build_spec(hb: &HostBuildPlan) -> HostBuildSpec {
    HostBuildSpec {
        enabled: hb.enabled,
        mode: hb.mode,
        profile_id: hb.profile_id.clone(),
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
    }
}

pub fn idle(policy: IdlePolicy) -> anclav_vmm_protocol::IdlePolicy {
    let ms = |d: Option<std::time::Duration>| d.map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
    anclav_vmm_protocol::IdlePolicy {
        reclaim_after_ms: ms(policy.give_back_after),
        stop_after_ms: ms(policy.stop_after),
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
        serial: plan.disk_serial.second().as_str().to_owned(),
        path: plan.system_layer.clone(),
        read_only: true,
    };
    let browser = plan.browser_layer.as_ref().map(|path| DiskSpec {
        serial: plan.disk_serial.third().as_str().to_owned(),
        path: path.clone(),
        read_only: true,
    });
    let fonts = plan.browser_fonts.as_ref().map(|path| DiskSpec {
        serial: plan.disk_serial.fonts().as_str().to_owned(),
        path: path.clone(),
        read_only: true,
    });
    let browser_override = plan.browser_override.as_ref().map(|path| DiskSpec {
        serial: plan.disk_serial.browser_override().as_str().to_owned(),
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
