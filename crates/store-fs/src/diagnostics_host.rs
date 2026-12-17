//! Host environment inspection, bounded log tailing, and fast network probes
//! shared by `anclav doctor`, `anclav bug-report`, and desktop diagnostics.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, SystemTime};

use super::redact::redact_proxy_url;
use crate::manager_program::host_command;

const MIB: u64 = 1 << 20;
const KIB: u64 = 1024;
const MAX_WALK_DEPTH: usize = 8;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
const PROBE_FALLBACK_ADDR: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)), 443);

/// Snapshot of host OS, CPU, memory, and volume space for diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostSnapshot {
    pub os: String,
    pub arch: String,
    pub cpu: String,
    pub ram_total_bytes: Option<u64>,
    pub ram_available_bytes: Option<u64>,
    pub disk_total_bytes: Option<u64>,
    pub disk_free_bytes: Option<u64>,
}

/// Collects host OS, CPU, memory, and volume statistics for `data_dir`.
#[must_use]
pub fn host_snapshot(data_dir: &Path) -> HostSnapshot {
    let (disk_total_bytes, disk_free_bytes) = volume_space(data_dir).unzip();
    HostSnapshot {
        os: host_os_version(),
        arch: std::env::consts::ARCH.to_owned(),
        cpu: host_cpu_brand(),
        ram_total_bytes: host_memory_bytes(),
        ram_available_bytes: host_available_memory_bytes(),
        disk_total_bytes,
        disk_free_bytes,
    }
}

/// Returns `(total_bytes, free_bytes)` for the volume holding `dir` (or its
/// nearest existing ancestor).
#[must_use]
pub fn volume_space(dir: &Path) -> Option<(u64, u64)> {
    let existing = dir.ancestors().find(|p| p.exists())?;
    let fs = rustix::fs::statvfs(existing).ok()?;
    Some((
        fs.f_frsize.saturating_mul(fs.f_blocks),
        fs.f_frsize.saturating_mul(fs.f_bavail),
    ))
}

/// Total physical RAM in bytes.
#[must_use]
pub fn host_memory_bytes() -> Option<u64> {
    if cfg!(target_os = "macos") {
        let out = run_stdout("sysctl", &["-n", "hw.memsize"])?;
        out.trim().parse().ok()
    } else {
        let info = fs::read_to_string("/proc/meminfo").ok()?;
        parse_meminfo_kib(&info, "MemTotal:").map(|k| k.saturating_mul(KIB))
    }
}

/// Best-effort live available RAM in bytes (via `vm_stat` on macOS or
/// `/proc/meminfo` on Linux; zero `unsafe`).
#[must_use]
pub fn host_available_memory_bytes() -> Option<u64> {
    if cfg!(target_os = "macos") {
        let out = run_stdout("vm_stat", &[])?;
        parse_vm_stat(&out)
    } else {
        let info = fs::read_to_string("/proc/meminfo").ok()?;
        parse_meminfo_kib(&info, "MemAvailable:").map(|k| k.saturating_mul(KIB))
    }
}

fn parse_meminfo_kib(info: &str, key: &str) -> Option<u64> {
    info.lines()
        .find(|l| l.starts_with(key))?
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()
}

/// Parses `vm_stat` output into reclaimable + free memory in bytes.
pub(crate) fn parse_vm_stat(output: &str) -> Option<u64> {
    let first = output.lines().next()?;
    let after = first.split("page size of ").nth(1)?;
    let page_size: u64 = after.split_whitespace().next()?.parse().ok()?;
    let mut pages = 0u64;
    let mut found_any = false;
    for line in output.lines().skip(1) {
        let Some((label, val)) = line.split_once(':') else {
            continue;
        };
        let label = label.trim();
        if matches!(
            label,
            "Pages free" | "Pages inactive" | "Pages speculative" | "Pages purgeable"
        ) {
            let count: u64 = val.trim().trim_end_matches('.').parse().ok()?;
            pages = pages.saturating_add(count);
            found_any = true;
        }
    }
    found_any.then(|| pages.saturating_mul(page_size))
}

fn host_os_version() -> String {
    if cfg!(target_os = "macos") {
        let name = run_stdout("sw_vers", &["-productName"]).unwrap_or_else(|| "macOS".into());
        let ver = run_stdout("sw_vers", &["-productVersion"]).unwrap_or_default();
        let build = run_stdout("sw_vers", &["-buildVersion"]).unwrap_or_default();
        if ver.is_empty() {
            name.trim().to_owned()
        } else if build.is_empty() {
            format!("{} {}", name.trim(), ver.trim())
        } else {
            format!("{} {} ({})", name.trim(), ver.trim(), build.trim())
        }
    } else {
        let release = run_stdout("uname", &["-r"]).unwrap_or_default();
        if release.is_empty() {
            std::env::consts::OS.to_owned()
        } else {
            format!("{} {}", std::env::consts::OS, release.trim())
        }
    }
}

fn host_cpu_brand() -> String {
    if cfg!(target_os = "macos") {
        run_stdout("sysctl", &["-n", "machdep.cpu.brand_string"])
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| std::env::consts::ARCH.to_owned())
    } else {
        fs::read_to_string("/proc/cpuinfo")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("model name"))
                    .and_then(|l| l.split_once(':'))
                    .map(|(_, v)| v.trim().to_owned())
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| std::env::consts::ARCH.to_owned())
    }
}

/// A host tool's output when it succeeds; the tool is found in absolute folders
/// only and runs with a fixed `PATH` and an empty environment.
pub(crate) fn run_stdout(cmd: &str, args: &[&str]) -> Option<String> {
    let out = host_command(cmd, &[])?.args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Sums regular file sizes under `dir` without following symlinks.
#[must_use]
pub fn dir_size_bytes(dir: &Path) -> u64 {
    walk_size(dir, 0)
}

fn walk_size(dir: &Path, depth: usize) -> u64 {
    if depth >= MAX_WALK_DEPTH {
        return 0;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_file() {
            total = total.saturating_add(meta.len());
        } else if meta.is_dir() {
            total = total.saturating_add(walk_size(&path, depth + 1));
        }
    }
    total
}

/// Reads at most the trailing `max_bytes` of a regular file (never symlinks or
/// FIFOs, opened atomically with `O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC`) and
/// returns its last `max_lines` lines.
#[must_use]
pub fn tail_lines_bounded(path: &Path, max_lines: usize, max_bytes: u64) -> Option<Vec<String>> {
    use rustix::fs::{Mode, OFlags};

    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let fd = rustix::fs::open(path, flags, Mode::empty()).ok()?;
    let mut file = File::from(fd);
    let meta = file.metadata().ok()?;
    if !meta.file_type().is_file() {
        return None;
    }
    let len = meta.len();
    let start = len.saturating_sub(max_bytes);
    if start > 0 {
        file.seek(SeekFrom::Start(start)).ok()?;
    }
    let mut buf = Vec::new();
    file.take(max_bytes).read_to_end(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf);
    let mut lines: Vec<&str> = text.lines().collect();
    // If we sought into the middle of a line, drop the partial leading fragment.
    if start > 0 && !lines.is_empty() {
        lines.remove(0);
    }
    let keep = lines.len().saturating_sub(max_lines);
    Some(lines[keep..].iter().map(|l| (*l).to_owned()).collect())
}

/// Finds the most recently modified regular `vmm.log` under `runs_dir`.
#[must_use]
pub fn latest_vmm_log(runs_dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(runs_dir).ok()?;
    let mut newest: Option<(SystemTime, PathBuf)> = None;
    for entry in entries.flatten() {
        let candidate = entry.path().join("vmm.log");
        let Ok(meta) = fs::symlink_metadata(&candidate) else {
            continue;
        };
        if !meta.file_type().is_file() {
            continue;
        }
        let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        if newest.as_ref().is_none_or(|(prev, _)| mtime > *prev) {
            newest = Some((mtime, candidate));
        }
    }
    newest.map(|(_, path)| path)
}

const HOST_PROXY_ENVS: [&str; 7] = [
    "ANCLAV_HOST_PROXY",
    "HTTPS_PROXY",
    "https_proxy",
    "ALL_PROXY",
    "all_proxy",
    "HTTP_PROXY",
    "http_proxy",
];

/// Detects a configured host proxy (env vars or macOS `scutil --proxy`) using
/// the same precedence as `anclav-release`'s host download client.
/// Returns `(raw_target_for_probe, redacted_display)`.
pub(crate) fn detect_host_proxy() -> Option<(String, String)> {
    detect_host_proxy_with(
        |var| std::env::var(var).ok(),
        || {
            cfg!(target_os = "macos")
                .then(|| run_stdout("scutil", &["--proxy"]))
                .flatten()
        },
    )
}

pub(super) fn detect_host_proxy_with(
    env: impl Fn(&str) -> Option<String>,
    scutil: impl FnOnce() -> Option<String>,
) -> Option<(String, String)> {
    for var in HOST_PROXY_ENVS {
        if let Some(val) = env(var) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return Some((trimmed.to_owned(), format!("{var}={}", redact_proxy_url(trimmed))));
            }
        }
    }
    scutil().and_then(|out| parse_scutil_proxy(&out))
}

pub(super) fn parse_scutil_proxy(output: &str) -> Option<(String, String)> {
    #[derive(Default)]
    struct Entry<'a> {
        enabled: bool,
        host: Option<&'a str>,
        port: Option<u16>,
    }

    let (mut secure, mut socks, mut plain) = (Entry::default(), Entry::default(), Entry::default());
    let mut depth: usize = 0;
    for raw_line in output.lines() {
        let line = raw_line.trim();
        let opens = line.bytes().filter(|&b| b == b'{').count();
        let closes = line.bytes().filter(|&b| b == b'}').count();
        if depth == 1
            && opens == 0
            && closes == 0
            && let Some((key, val)) = line.split_once(':')
        {
            let (key, val) = (key.trim(), val.trim());
            let host = (!val.is_empty()).then_some(val);
            let port = val.parse::<u16>().ok().filter(|&p| p > 0);
            match key {
                "HTTPSEnable" => secure.enabled = val == "1",
                "HTTPSProxy" => secure.host = host,
                "HTTPSPort" => secure.port = port,
                "SOCKSEnable" => socks.enabled = val == "1",
                "SOCKSProxy" => socks.host = host,
                "SOCKSPort" => socks.port = port,
                "HTTPEnable" => plain.enabled = val == "1",
                "HTTPProxy" => plain.host = host,
                "HTTPPort" => plain.port = port,
                _ => {}
            }
        }
        depth = depth.saturating_add(opens).saturating_sub(closes);
    }
    for (entry, scheme) in [(secure, "https"), (socks, "socks5"), (plain, "http")] {
        if entry.enabled
            && let (Some(host), Some(port)) = (entry.host, entry.port)
        {
            let raw = if host.contains(':') && !host.starts_with('[') {
                format!("{scheme}://[{host}]:{port}")
            } else {
                format!("{scheme}://{host}:{port}")
            };
            let shown = format!("system {scheme} proxy ({})", redact_proxy_url(&raw));
            return Some((raw, shown));
        }
    }
    None
}

/// Fast, strictly bounded (2s max) TCP reachability probe.
pub(crate) fn probe_connectivity(raw_proxy: Option<&str>) -> Result<String, String> {
    if let Some(proxy) = raw_proxy
        && let Some(host_port) = extract_host_port(proxy)
    {
        let (tx, rx) = mpsc::channel();
        let target = host_port.clone();
        let _ = std::thread::Builder::new()
            .name("doctor-net-probe".into())
            .spawn(move || {
                let res = target
                    .to_socket_addrs()
                    .ok()
                    .and_then(|mut it| it.next())
                    .ok_or_else(|| "could not resolve proxy host".to_owned())
                    .and_then(|addr| {
                        TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)
                            .map(|_| "proxy reachable".to_owned())
                            .map_err(|e| format!("proxy unreachable ({e})"))
                    });
                let _ = tx.send(res);
            });
        return match rx.recv_timeout(CONNECT_TIMEOUT + Duration::from_millis(200)) {
            Ok(res) => res,
            Err(_) => Err("proxy probe timed out".to_owned()),
        };
    }
    TcpStream::connect_timeout(&PROBE_FALLBACK_ADDR, CONNECT_TIMEOUT)
        .map(|_| "direct TCP reachable".to_owned())
        .map_err(|e| format!("no direct TCP connectivity ({e})"))
}

fn extract_host_port(raw: &str) -> Option<String> {
    let rest = raw.split_once("://").map_or(raw, |(_, r)| r);
    let authority = rest.split('/').next().unwrap_or(rest);
    let host_port = authority.rsplit_once('@').map_or(authority, |(_, hp)| hp);
    if host_port.is_empty() {
        return None;
    }
    if host_port.contains(':') {
        Some(host_port.to_owned())
    } else {
        Some(format!("{host_port}:8080"))
    }
}

/// Formats bytes as MiB or GiB for diagnostic reports.
#[must_use]
pub fn format_bytes(bytes: u64) -> String {
    const GIB: u64 = 1 << 30;
    if bytes >= GIB {
        let tenths = bytes.saturating_mul(10) / GIB;
        format!("{}.{} GiB", tenths / 10, tenths % 10)
    } else {
        format!("{} MiB", bytes / MIB)
    }
}
