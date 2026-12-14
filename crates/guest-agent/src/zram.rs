//! Compressed in-RAM swap (`zram0`), set up best-effort at boot.
//!
//! Pure RAM (zero disk writes, zero secret-on-disk exposure): cold anonymous
//! pages compress into `zram0` and free 4 KiB pages that `page_reporting`
//! (lowered to 16 KiB in `reclaim`) returns to the host. Never fails boot: if
//! the kernel lacks `zram` or a step fails, the failure is logged and boot
//! continues without swap.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "enable() runs on Linux; parsers are tested on host")
)]

#[cfg(target_os = "linux")]
use std::fs;
#[cfg(target_os = "linux")]
use std::path::Path;
#[cfg(target_os = "linux")]
use std::time::Duration;

#[cfg(target_os = "linux")]
use crate::system::cmd_by;
#[cfg(target_os = "linux")]
use crate::work::Deadline;

const PROC_SWAPS: &str = "/proc/swaps";
const PROC_MEMINFO: &str = "/proc/meminfo";
const ZRAM_SYS_DIR: &str = "/sys/block/zram0";
const ZRAM_RESET: &str = "/sys/block/zram0/reset";
const ZRAM_COMP_ALGORITHM: &str = "/sys/block/zram0/comp_algorithm";
const ZRAM_DISKSIZE: &str = "/sys/block/zram0/disksize";
const ZRAM_DEV: &str = "/dev/zram0";
const SWAP_PRIORITY: &str = "100";
#[cfg(target_os = "linux")]
const SETUP_LIMIT: Duration = Duration::from_secs(10);

const KIB: u64 = 1024;
const MIB: u64 = 1024 * KIB;
const GIB: u64 = 1024 * MIB;
const PAGE_SIZE: u64 = 4096;
const MIN_DISK_BYTES: u64 = 256 * MIB;
const MAX_DISK_BYTES: u64 = 2 * GIB;

/// Preferred VM tuning for RAM-backed compressed swap: prefer compressing cold
/// anonymous pages (`swappiness = 133`), read single pages (`page-cluster = 0`),
/// avoid boost spikes, keep modest free watermark headroom, and let `kcompactd`
/// proactively coalesce freed pages into 2 MiB blocks for free-page reporting.
const SYSCTLS: [(&str, &str); 5] = [
    ("/proc/sys/vm/swappiness", "133"),
    ("/proc/sys/vm/page-cluster", "0"),
    ("/proc/sys/vm/watermark_boost_factor", "0"),
    ("/proc/sys/vm/watermark_scale_factor", "125"),
    ("/proc/sys/vm/compaction_proactiveness", "35"),
];

/// Enables `zram0` on a background thread so guest boot and vsock readiness
/// never block on module loading or swap setup.
#[cfg(target_os = "linux")]
pub fn enable_in_background() {
    if let Err(e) = std::thread::Builder::new().name("zram".into()).spawn(enable) {
        eprintln!("guest-agent: start zram setup thread: {e}");
    }
}

/// Enables `zram0` compressed swap and tunes VM sysctls; idempotent, bounded by
/// [`SETUP_LIMIT`], and best-effort so it never interrupts guest boot.
#[cfg(target_os = "linux")]
fn enable() {
    let deadline = Deadline::after(SETUP_LIMIT);
    if fs::read_to_string(PROC_SWAPS).is_ok_and(|swaps| has_active_zram(&swaps)) {
        tune_sysctls();
        return;
    }
    if !Path::new(ZRAM_SYS_DIR).exists() {
        if let Err(e) = cmd_by(&deadline, "modprobe", &["zram"]) {
            eprintln!("guest-agent: zram unavailable: {e:#}");
            return;
        }
        if !Path::new(ZRAM_SYS_DIR).exists() {
            eprintln!("guest-agent: zram device {ZRAM_SYS_DIR} did not appear");
            return;
        }
    }
    let meminfo = match fs::read_to_string(PROC_MEMINFO) {
        Ok(text) => text,
        Err(e) => {
            eprintln!("guest-agent: read {PROC_MEMINFO}: {e}");
            return;
        }
    };
    let Some(mem_total) = parse_mem_total(&meminfo) else {
        eprintln!("guest-agent: could not parse MemTotal from {PROC_MEMINFO}");
        return;
    };
    let disk_bytes = zram_disk_bytes(mem_total);
    if fs::read_to_string(ZRAM_DISKSIZE).is_ok_and(|s| s.trim() != "0")
        && let Err(e) = fs::write(ZRAM_RESET, "1")
    {
        eprintln!("guest-agent: reset {ZRAM_DEV}: {e}");
        return;
    }
    let algo = configure_algorithm();
    if let Err(e) = fs::write(ZRAM_DISKSIZE, disk_bytes.to_string()) {
        eprintln!("guest-agent: set {ZRAM_DISKSIZE}: {e}");
        return;
    }
    if let Err(e) = cmd_by(&deadline, "mkswap", &[ZRAM_DEV]) {
        eprintln!("guest-agent: mkswap {ZRAM_DEV}: {e:#}");
        return;
    }
    if let Err(e) = cmd_by(&deadline, "swapon", &["-p", SWAP_PRIORITY, ZRAM_DEV]) {
        eprintln!("guest-agent: swapon {ZRAM_DEV}: {e:#}");
        return;
    }
    tune_sysctls();
    eprintln!(
        "guest-agent: zram swap enabled ({} MiB, {algo})",
        disk_bytes / MIB
    );
}

#[cfg(target_os = "linux")]
fn configure_algorithm() -> &'static str {
    let Ok(available) = fs::read_to_string(ZRAM_COMP_ALGORITHM) else {
        return "default";
    };
    let Some(algo) = pick_comp_algorithm(&available) else {
        return "default";
    };
    match fs::write(ZRAM_COMP_ALGORITHM, algo) {
        Ok(()) => algo,
        Err(e) => {
            eprintln!("guest-agent: set zram algorithm {algo}: {e}");
            "default"
        }
    }
}

#[cfg(target_os = "linux")]
fn tune_sysctls() {
    for (path, value) in SYSCTLS {
        if let Err(e) = fs::write(path, value) {
            eprintln!("guest-agent: set {path}={value}: {e}");
        }
    }
}

/// Returns `true` when `/proc/swaps` already lists an active `/dev/zram*` device.
pub fn has_active_zram(swaps: &str) -> bool {
    swaps
        .lines()
        .skip(1)
        .filter_map(|line| line.split_whitespace().next())
        .any(|device| device.starts_with("/dev/zram"))
}

/// Parses `MemTotal` from `/proc/meminfo` and returns total RAM in bytes.
pub fn parse_mem_total(meminfo: &str) -> Option<u64> {
    let line = meminfo.lines().find(|l| l.starts_with("MemTotal:"))?;
    let rest = line.strip_prefix("MemTotal:")?;
    let mut parts = rest.split_whitespace();
    let value: u64 = parts.next()?.parse().ok()?;
    match parts.next() {
        Some("kB") | None => value.checked_mul(KIB),
        Some("B") => Some(value),
        Some(_) => None,
    }
}

/// Computes `clamp(mem_total / 2, 256 MiB, 2 GiB)`, aligned down to a 4 KiB page.
pub const fn zram_disk_bytes(mem_total_bytes: u64) -> u64 {
    let half = mem_total_bytes / 2;
    let clamped = if half < MIN_DISK_BYTES {
        MIN_DISK_BYTES
    } else if half > MAX_DISK_BYTES {
        MAX_DISK_BYTES
    } else {
        half
    };
    clamped & !(PAGE_SIZE - 1)
}

/// Picks `zstd` if listed in `/sys/block/zram0/comp_algorithm`, else `lz4`,
/// else `None` (keep the kernel default).
pub fn pick_comp_algorithm(available: &str) -> Option<&'static str> {
    let mut has_lz4 = false;
    for token in available.split_whitespace() {
        let name = token.trim_start_matches('[').trim_end_matches(']');
        if name == "zstd" {
            return Some("zstd");
        }
        if name == "lz4" {
            has_lz4 = true;
        }
    }
    has_lz4.then_some("lz4")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mem_total_in_kib_and_rejects_malformed_input() {
        let sample = "MemTotal:        4012340 kB\nMemFree:         3500000 kB\n";
        assert_eq!(parse_mem_total(sample), Some(4_012_340 * KIB));
        assert_eq!(parse_mem_total("MemTotal: 512\n"), Some(512 * KIB));
        assert_eq!(parse_mem_total("MemTotal: 4096 B\n"), Some(4096));
        assert_eq!(parse_mem_total("MemFree: 1024 kB\n"), None);
        assert_eq!(parse_mem_total("MemTotal: abc kB\n"), None);
        assert_eq!(parse_mem_total("MemTotal: 1024 MB\n"), None);
        assert_eq!(parse_mem_total("MemTotal: 18446744073709551615 kB\n"), None);
        assert_eq!(parse_mem_total(""), None);
    }

    #[test]
    fn disk_size_is_clamped_and_page_aligned() {
        assert_eq!(zram_disk_bytes(0), MIN_DISK_BYTES);
        assert_eq!(zram_disk_bytes(256 * MIB), MIN_DISK_BYTES);
        assert_eq!(zram_disk_bytes(512 * MIB), MIN_DISK_BYTES);
        assert_eq!(zram_disk_bytes(2 * GIB), GIB);
        assert_eq!(zram_disk_bytes(4 * GIB), MAX_DISK_BYTES);
        assert_eq!(zram_disk_bytes(16 * GIB), MAX_DISK_BYTES);

        // Odd KiB count (typical 4 GiB VM after firmware/kernel reservations):
        // half is not 4 KiB-aligned, so it aligns down to a multiple of 4096.
        let typical_4gib = 4_012_340 * KIB;
        let disk = zram_disk_bytes(typical_4gib);
        assert_eq!(disk % PAGE_SIZE, 0);
        assert!((MIN_DISK_BYTES..=MAX_DISK_BYTES).contains(&disk));
        assert_eq!(disk, 2_054_316_032);
    }

    #[test]
    fn picks_zstd_then_lz4_then_none() {
        assert_eq!(
            pick_comp_algorithm("lzo [lzo-rle] lz4 lz4hc 842 zstd\n"),
            Some("zstd")
        );
        assert_eq!(pick_comp_algorithm("[zstd] lzo lz4"), Some("zstd"));
        assert_eq!(pick_comp_algorithm("lzo [lzo-rle] lz4 lz4hc"), Some("lz4"));
        assert_eq!(pick_comp_algorithm("[lz4] lzo"), Some("lz4"));
        assert_eq!(pick_comp_algorithm("lzo [lzo-rle] 842"), None);
        assert_eq!(pick_comp_algorithm(""), None);
    }

    #[test]
    fn detects_active_zram_swap_idempotently() {
        let header_only = "Filename\t\t\t\tType\t\tSize\t\tUsed\t\tPriority\n";
        assert!(!has_active_zram(header_only));
        assert!(!has_active_zram(""));

        let disk_swap = format!("{header_only}/dev/vda2\tpartition\t1048572\t0\t-2\n");
        assert!(!has_active_zram(&disk_swap));

        let zram0 = format!("{header_only}/dev/zram0\tpartition\t2097148\t0\t100\n");
        assert!(has_active_zram(&zram0));

        let zram1 = format!("{disk_swap}/dev/zram1\tpartition\t524284\t128\t100\n");
        assert!(has_active_zram(&zram1));
    }

    #[test]
    fn guest_paths_and_sysctls_never_mention_project_name() {
        for text in [
            PROC_SWAPS,
            PROC_MEMINFO,
            ZRAM_SYS_DIR,
            ZRAM_RESET,
            ZRAM_COMP_ALGORITHM,
            ZRAM_DISKSIZE,
            ZRAM_DEV,
            SWAP_PRIORITY,
        ]
        .into_iter()
        .chain(SYSCTLS.iter().flat_map(|(k, v)| [*k, *v]))
        {
            let lower = text.to_lowercase();
            assert!(!lower.contains("anclav") && !lower.contains("enclave"));
        }
    }
}
