//! This host: what it can give one machine, and its own values that no guest may show.

#[path = "host_linux.rs"]
mod linux;

use std::path::{Path, PathBuf};
use std::process::Command;

use anclav_app::{HostFacts, HostInfo, HostValue};
use anclav_domain::ResourceLimits;

/// Share of the host's memory one machine takes without slowing the host down;
/// a machine may take more (up to all of it), with a warning.
const MEMORY_SHARE_PERCENT: u64 = 75;
const MIB: u64 = 1 << 20;
/// Share of the volume's free space kept out of the comfortable disk size: the
/// host needs room of its own, and the free space moves while a machine writes.
const DISK_FREE_MARGIN_PERCENT: u64 = 10;
/// What a volume that cannot be read is taken to hold: a new profile's disk.
const UNKNOWN_VOLUME_MIB: u32 = 64 * 1024;

/// What this host gives a machine. Its disk limits are those of the volume that
/// holds the data directory, read each time they are asked for (never kept:
/// free space moves).
#[derive(Debug, Clone)]
pub struct HostLimits {
    data_dir: PathBuf,
}

impl HostLimits {
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            data_dir: data_dir.into(),
        }
    }
}

/// The capacity and the free space of the volume holding `dir` (or, before it
/// exists, its nearest existing parent), in bytes.
fn volume_bytes(dir: &Path) -> Option<(u64, u64)> {
    let existing = dir.ancestors().find(|p| p.exists())?;
    let fs = rustix::fs::statvfs(existing).ok()?;
    Some((
        fs.f_frsize.saturating_mul(fs.f_blocks),
        fs.f_frsize.saturating_mul(fs.f_bavail),
    ))
}

/// A volume's whole size and its comfortable disk size, in MiB: the free space
/// less the margin.
fn disk_mib(capacity_bytes: u64, free_bytes: u64) -> (u32, u32) {
    let mib = |bytes: u64| u32::try_from(bytes / MIB).unwrap_or(u32::MAX);
    let comfortable = free_bytes / 100 * (100 - DISK_FREE_MARGIN_PERCENT);
    (mib(capacity_bytes), mib(comfortable))
}

fn host_memory_bytes() -> Option<u64> {
    if cfg!(target_os = "macos") {
        let out = Command::new("sysctl").args(["-n", "hw.memsize"]).output().ok()?;
        String::from_utf8_lossy(&out.stdout).trim().parse().ok()
    } else {
        let info = std::fs::read_to_string("/proc/meminfo").ok()?;
        let kib: u64 = info
            .lines()
            .find(|l| l.starts_with("MemTotal:"))?
            .split_whitespace()
            .nth(1)?
            .parse()
            .ok()?;
        Some(kib * 1024)
    }
}

/// The person's account name and home folder, from the user database (not `$HOME`,
/// which a caller can set to anything).
pub fn host_user() -> Option<(String, PathBuf)> {
    let user = nix::unistd::User::from_uid(nix::unistd::Uid::current()).ok()??;
    Some((user.name, user.dir))
}

/// This host's own values, for the privacy check to look for inside a guest.
#[derive(Debug, Clone, Copy)]
pub struct HostMarkers;

/// Shorter values would match by chance.
const MARKER_MIN_LEN: usize = 3;

fn output(cmd: &str, args: &[&str]) -> String {
    Command::new(cmd)
        .args(args)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default()
}

#[cfg(target_os = "macos")]
fn collect_os_markers(m: &mut Vec<(HostValue, String)>) {
    m.push((
        HostValue::Cpu,
        output("sysctl", &["-n", "machdep.cpu.brand_string"]),
    ));
    m.push((HostValue::Maker, "Apple".to_owned()));
    let serial = output("ioreg", &["-rd1", "-c", "IOPlatformExpertDevice"]);
    if let Some(s) = serial.lines().find(|l| l.contains("IOPlatformSerialNumber")) {
        m.push((
            HostValue::Serial,
            s.rsplit('"').nth(1).unwrap_or_default().to_owned(),
        ));
    }
    // The host's resolvers and router: a guest that knew them would know its network.
    for line in output("scutil", &["--dns"]).lines() {
        if let Some((key, value)) = line.split_once(':')
            && key.trim().starts_with("nameserver[")
        {
            m.push((HostValue::DnsServer, value.trim().to_owned()));
        }
    }
    for line in output("route", &["-n", "get", "default"]).lines() {
        if let Some(gw) = line.trim().strip_prefix("gateway:") {
            m.push((HostValue::Gateway, gw.trim().to_owned()));
        }
    }
    for line in output("ifconfig", &[]).lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            ["ether", mac, ..] => m.push((HostValue::Mac, (*mac).to_owned())),
            ["inet", ip, ..] if !ip.starts_with("127.") => m.push((HostValue::Ip, (*ip).to_owned())),
            _ => {}
        }
    }
}

#[cfg(target_os = "linux")]
fn collect_os_markers(m: &mut Vec<(HostValue, String)>) {
    linux::collect(m);
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn collect_os_markers(_m: &mut Vec<(HostValue, String)>) {}

impl HostFacts for HostMarkers {
    fn markers(&self) -> Vec<(HostValue, String)> {
        let host_name = {
            let raw = output("hostname", &["-s"]);
            #[cfg(target_os = "linux")]
            if raw.is_empty()
                && let Ok(file) = std::fs::read_to_string("/proc/sys/kernel/hostname")
            {
                file.trim().split('.').next().unwrap_or_default().to_owned()
            } else {
                raw
            }
            #[cfg(not(target_os = "linux"))]
            raw
        };
        let mut m = vec![
            (HostValue::Name, host_name),
            (HostValue::User, std::env::var("USER").unwrap_or_default()),
            (HostValue::Home, std::env::var("HOME").unwrap_or_default()),
            (HostValue::Hypervisor, "krun".to_owned()),
        ];
        collect_os_markers(&mut m);
        m.retain(|(_, v)| v.len() >= MARKER_MIN_LEN);
        m.sort();
        m.dedup();
        m
    }

    fn root_disk_bytes(&self) -> Option<u64> {
        let df = output("df", &["-k", "/"]);
        let kib: u64 = df.lines().nth(1)?.split_whitespace().nth(1)?.parse().ok()?;
        Some(kib * 1024)
    }
}

impl HostInfo for HostLimits {
    fn limits(&self) -> ResourceLimits {
        let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
        let memory = host_memory_bytes().unwrap_or(4096 * MIB);
        let (max_disk_mib, comfortable_disk_mib) = volume_bytes(&self.data_dir)
            .map_or((UNKNOWN_VOLUME_MIB, UNKNOWN_VOLUME_MIB), |(capacity, free)| {
                disk_mib(capacity, free)
            });
        ResourceLimits {
            max_cores: u8::try_from(cores).unwrap_or(u8::MAX),
            max_memory_mib: u32::try_from(memory / MIB).unwrap_or(u32::MAX),
            comfortable_memory_mib: u32::try_from(memory * MEMORY_SHARE_PERCENT / 100 / MIB)
                .unwrap_or(u32::MAX),
            max_disk_mib,
            comfortable_disk_mib,
        }
    }

    fn login_name(&self) -> String {
        std::env::var("USER").unwrap_or_default()
    }
}

/// What names the person (their home folder, their account name): a file holding one
/// is not copied into the guest. Empty when the user database has no entry, and the
/// VMM then does not sync at all.
pub fn host_markers() -> Vec<String> {
    let Some((name, home)) = host_user() else {
        return Vec::new();
    };
    let home = home.to_string_lossy().into_owned();
    [home, name]
        .into_iter()
        .filter(|m| m.len() >= MARKER_MIN_LEN && m != "/")
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1 << 30;

    #[test]
    fn the_comfortable_disk_is_the_free_space_less_a_tenth() {
        assert_eq!(disk_mib(500 * GIB, 200 * GIB), (500 * 1024, 180 * 1024));
        assert_eq!(disk_mib(500 * GIB, 0), (500 * 1024, 0));
        assert_eq!(disk_mib(u64::MAX, 0).0, u32::MAX);
    }

    #[test]
    fn a_data_dir_not_made_yet_reads_its_parent_volume() {
        let dir = tempfile::tempdir().unwrap();
        let (capacity, free) = volume_bytes(&dir.path().join("not/made/yet")).unwrap();
        assert!(capacity > 0 && free <= capacity);
    }

    #[test]
    fn linux_marker_parsers_extract_cpu_dmi_dns_gateway_ip_and_mac() {
        assert_eq!(
            linux::parse_cpuinfo("model name\t: AMD Ryzen 9\n"),
            ["AMD Ryzen 9"]
        );
        assert_eq!(linux::clean_dmi_value("Default string\n"), None);
        assert_eq!(
            linux::clean_dmi_value("ThinkPad X1\n").as_deref(),
            Some("ThinkPad X1")
        );
        assert_eq!(
            linux::parse_resolv_conf("# c\nnameserver 127.0.0.53\nnameserver 10.0.0.53\n"),
            ["10.0.0.53"]
        );
        let gw_hex = format!("{:08X}", u32::from_ne_bytes([192, 168, 1, 1]));
        let route =
            format!("Iface\tDestination\tGateway\neth0\t00000000\t{gw_hex}\neth0\t0001A8C0\t00000000\n");
        assert_eq!(linux::parse_proc_net_route(&route), ["192.168.1.1"]);
        assert_eq!(
            linux::parse_ip_addr("1: lo inet 127.0.0.1/8\n2: eth0 inet 10.1.2.3/24 brd 10.1.2.255\n"),
            ["10.1.2.3"]
        );
        assert_eq!(
            linux::parse_ip_link("2: eth0: <UP> link/ether 52:54:00:12:34:56 brd ff:ff:ff:ff:ff:ff\n"),
            ["52:54:00:12:34:56"]
        );
    }
}
