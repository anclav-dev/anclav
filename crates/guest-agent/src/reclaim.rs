//! Gives memory back to the host cleanly during both active browsing and idle.
//!
//! Free page reporting hands the host the guest's free memory in pieces of
//! `page_reporting_order` and up. On macOS (`libkrun` patch 0003), whole 2 MiB
//! blocks (`order = 9`) are replaced via `map_fresh_blocks()`, immediately
//! freeing both resident and XNU-compressed (`CMPRS`) pages from `phys_footprint`.
//! Smaller ranges (`order = 2`, 16 KiB) only call `MADV_FREE_REUSABLE`, which
//! cannot discard already-compressed pages while remapped into Hypervisor.framework,
//! and prematurely sets Linux's `PageReported` flag so coalesced 2 MiB blocks are
//! never reported later.
//!
//! Therefore:
//! - During active use (especially while the browser runs), `page_reporting_order`
//!   stays at `9` (2 MiB) so `kcompactd` coalesces freed pages into full 2 MiB
//!   blocks that drop straight out of macOS `phys_footprint`.
//! - While the browser is active, a dedicated Condvar-parked watcher (0% CPU when
//!   the browser is closed) runs every 45 s to gently trim excess Linux file page
//!   cache (`swappiness=0`) and, when anonymous usage is high, compress a bounded
//!   slice of cold background-tab pages into `zram0` (4:1 ratio, zero tab reload).
//! - After the browser closes or on idle (`HostMessage::Reclaim`), full cgroup
//!   reclaim + compaction runs at `order = 9` first so every freed 2 MiB block is
//!   destroyed on the host, then briefly sweeps remaining 16 KiB pieces at `order = 2`.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "runs on Linux; request planner is tested on host")
)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use anyhow::{Context, Result};

const CGROUPS: &str = "/sys/fs/cgroup";
const COMPACT: &str = "/proc/sys/vm/compact_memory";
const PROC_MEMINFO: &str = "/proc/meminfo";
const PROC_BUDDYINFO: &str = "/proc/buddyinfo";
const REPORTING_ORDER: &str = "/sys/module/page_reporting/parameters/page_reporting_order";
/// 2 MiB in 4 KiB pages: matches libkrun's `RECLAIM_BLOCK_SIZE` so reported
/// blocks are replaced cleanly via `map_fresh_blocks()`.
const BLOCK_PAGE_ORDER: &str = "9";
/// 16 KiB in 4 KiB pages: the host's page, used only for the final idle sweep
/// after compaction has already released every whole 2 MiB block.
const HOST_PAGE_ORDER: &str = "2";

const KIB: u64 = 1024;
const MIB: u64 = 1024 * KIB;
const PAGE_BYTES: u64 = 4 * KIB;
/// Orders strictly below 2 MiB (`order = 9`): free pages stuck here cannot be
/// reported to `map_fresh_blocks()` until compacted.
const BLOCK_ORDER: usize = 9;
/// Compact during an active-browser pass only when at least 256 MiB of free
/// guest RAM is stranded below `order = 9`.
const ACTIVE_COMPACT_TRIGGER_BYTES: u64 = 256 * MIB;
/// Skip tiny or kernel-only cgroups (e.g. 4 KiB mount scopes).
const MIN_RECLAIM_BYTES: u64 = MIB;
/// Skip small cgroups during gentle active-browser passes.
const ACTIVE_MIN_CGROUP_BYTES: u64 = 32 * MIB;
/// Active-browser periodic reclaim cadence.
const ACTIVE_RECLAIM_INTERVAL: Duration = Duration::from_secs(45);
/// Trigger file-cache trim when Linux `Cached` exceeds this threshold.
const ACTIVE_CACHE_TRIGGER_BYTES: u64 = 192 * MIB;
/// Target file-cache floor kept warm for responsive browsing.
const ACTIVE_CACHE_KEEP_BYTES: u64 = 128 * MIB;
/// Cap per-pass gentle anonymous reclaim into `zram0` while browsing.
const ACTIVE_ANON_STEP_CAP_BYTES: u64 = 192 * MIB;
/// Minimum per-pass gentle anonymous reclaim worth invoking.
const ACTIVE_ANON_MIN_STEP_BYTES: u64 = 32 * MIB;
/// Trigger gentle background-tab `zram0` compression when `AnonPages` exceeds
/// 25% of `MemTotal` (~1 GiB on a 4 GiB VM).
const ACTIVE_ANON_TRIGGER_PCT: u64 = 25;

/// Whether the browser is currently running.
static BROWSER_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Condvar gate for the active-browser periodic reclaim thread (parked at 0% CPU
/// whenever the browser is closed).
fn active_gate() -> &'static (Mutex<bool>, Condvar) {
    static GATE: OnceLock<(Mutex<bool>, Condvar)> = OnceLock::new();
    GATE.get_or_init(|| (Mutex::new(false), Condvar::new()))
}

static WATCHER_STARTED: AtomicBool = AtomicBool::new(false);

/// Records whether the browser is currently running, switching reporting order
/// to whole 2 MiB blocks while active and waking/parking the periodic watcher.
pub fn set_browser_active(active: bool) {
    BROWSER_ACTIVE.store(active, Ordering::Release);
    if active {
        set_reporting_order(BLOCK_PAGE_ORDER);
        ensure_active_watcher();
    }
    let (lock, cv) = active_gate();
    let mut guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
    *guard = active;
    cv.notify_all();
}

/// Initializes free-page reporting at whole 2 MiB blocks (`order = 9`) so active
/// workloads coalesce cleanly into host-replaceable blocks instead of burning
/// `PageReported` on 16 KiB fragments.
pub fn report_small_pieces() {
    set_reporting_order(BLOCK_PAGE_ORDER);
}

fn set_reporting_order(order: &str) {
    if let Err(e) = fs::write(REPORTING_ORDER, order) {
        eprintln!("guest-agent: set free page reporting order to {order}: {e}");
    }
}

fn ensure_active_watcher() {
    if WATCHER_STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    if let Err(e) = std::thread::Builder::new()
        .name("browser-reclaim".into())
        .spawn(active_watcher_loop)
    {
        WATCHER_STARTED.store(false, Ordering::Release);
        eprintln!("guest-agent: start browser reclaim watcher: {e}");
    }
}

fn active_watcher_loop() {
    let (lock, cv) = active_gate();
    loop {
        let mut active = lock.lock().unwrap_or_else(PoisonError::into_inner);
        while !*active {
            active = cv.wait(active).unwrap_or_else(PoisonError::into_inner);
        }
        let (next, waited) = cv
            .wait_timeout_while(active, ACTIVE_RECLAIM_INTERVAL, |still| *still)
            .unwrap_or_else(PoisonError::into_inner);
        let still_active = *next;
        drop(next);
        if still_active && waited.timed_out() {
            active_browser_pass();
        }
    }
}

/// Whether a reclaim runs, and whether another was asked for meanwhile (its job
/// may have freed memory after the running one looked).
static STATE: Mutex<(bool, bool)> = Mutex::new((false, false));

/// Reclaims on a thread of its own; asks made while one runs make one more.
pub fn soon() {
    {
        let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
        if state.0 {
            state.1 = true;
            return;
        }
        *state = (true, false);
    }
    let spawned = std::thread::Builder::new().name("reclaim".into()).spawn(|| {
        loop {
            if let Err(e) = reclaim() {
                eprintln!("guest-agent: reclaim: {e:#}");
            }
            let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
            if !std::mem::take(&mut state.1) {
                state.0 = false;
                return;
            }
        }
    });
    if spawned.is_err() {
        *STATE.lock().unwrap_or_else(PoisonError::into_inner) = (false, false);
    }
}

fn reclaim() -> Result<()> {
    let browser_active = BROWSER_ACTIVE.load(Ordering::Acquire);
    set_reporting_order(BLOCK_PAGE_ORDER);
    for group in cgroup_dirs()? {
        reclaim_group(&group, browser_active);
    }
    if browser_active {
        return Ok(());
    }
    fs::write(COMPACT, "1").context("compact memory")?;
    // Give `page_reporting` a brief window at 2 MiB to hand whole blocks to
    // `map_fresh_blocks()`, then sweep any remaining 16 KiB tail pages while idle.
    std::thread::sleep(Duration::from_millis(250));
    if !BROWSER_ACTIVE.load(Ordering::Acquire) {
        set_reporting_order(HOST_PAGE_ORDER);
    }
    Ok(())
}

/// Gentle background pass while the browser is running: drops stale file cache
/// (`swappiness=0`) and, when anonymous usage exceeds 35% of RAM, compresses a
/// bounded slice of cold background-tab pages into `zram0`.
fn active_browser_pass() {
    let Ok(meminfo) = fs::read_to_string(PROC_MEMINFO) else {
        return;
    };
    let Some(mem) = parse_mem_snapshot(&meminfo) else {
        return;
    };
    let plan = plan_active_browser_reclaim(mem);
    if (plan.file > 0 || plan.anon > 0)
        && let Ok(groups) = cgroup_dirs()
    {
        let mut ranked: Vec<(u64, PathBuf)> = groups
            .into_iter()
            .filter_map(|p| {
                let bytes = fs::read_to_string(p.join("memory.current"))
                    .ok()?
                    .trim()
                    .parse::<u64>()
                    .ok()?;
                (bytes >= ACTIVE_MIN_CGROUP_BYTES).then_some((bytes, p))
            })
            .collect();
        ranked.sort_by(|a, b| b.0.cmp(&a.0));
        if plan.file > 0 {
            let req = format!("{} swappiness=0", plan.file);
            for (_, group) in &ranked {
                let _ = fs::write(group.join("memory.reclaim"), &req);
            }
        }
        if plan.anon > 0
            && let Some((_, largest)) = ranked.first()
        {
            // Target only the largest cgroup (where the browser runs) with a bounded
            // slice so cold background pages compress into `zram0` without touching
            // active working set or stalling foreground input.
            let _ = fs::write(largest.join("memory.reclaim"), plan.anon.to_string());
        }
    }
    if fs::read_to_string(PROC_BUDDYINFO)
        .ok()
        .is_some_and(|raw| fragmented_free_bytes(&raw) >= ACTIVE_COMPACT_TRIGGER_BYTES)
    {
        let _ = fs::write(COMPACT, "1");
    }
}

/// Total free bytes stranded in buddy orders `< 9` (`< 2 MiB`), which cannot
/// be reported to `libkrun`'s `map_fresh_blocks()` until compacted.
fn fragmented_free_bytes(buddyinfo: &str) -> u64 {
    buddyinfo
        .lines()
        .map(|line| {
            let Some((_, counts)) = line.split_once("zone") else {
                return 0;
            };
            counts
                .split_whitespace()
                .skip(1)
                .take(BLOCK_ORDER)
                .enumerate()
                .fold(0u64, |acc, (order, tok)| {
                    let blocks = tok.parse::<u64>().unwrap_or(0);
                    let chunk = PAGE_BYTES
                        .checked_shl(u32::try_from(order).unwrap_or(0))
                        .unwrap_or(0);
                    acc.saturating_add(blocks.saturating_mul(chunk))
                })
        })
        .fold(0u64, u64::saturating_add)
}

fn cgroup_dirs() -> Result<Vec<PathBuf>> {
    Ok(fs::read_dir(CGROUPS)
        .context("list cgroups")?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect())
}

/// Asks for what the group holds: when idle with `zram` active the kernel drops
/// cold page cache and compresses cold anonymous pages (returning `EAGAIN` for
/// the rest); while the browser is active it restricts reclaim to file pages.
fn reclaim_group(group: &Path, browser_active: bool) {
    let Ok(current) = fs::read_to_string(group.join("memory.current")) else {
        return;
    };
    let Ok(bytes) = current.trim().parse::<u64>() else {
        return;
    };
    let Some(request) = reclaim_request(bytes, browser_active) else {
        return;
    };
    let _ = fs::write(group.join("memory.reclaim"), request);
}

/// Formats the `memory.reclaim` request for a cgroup holding `current_bytes`,
/// or `None` when the cgroup is too small to bother reclaiming.
fn reclaim_request(current_bytes: u64, browser_active: bool) -> Option<String> {
    if current_bytes < MIN_RECLAIM_BYTES {
        return None;
    }
    if browser_active {
        Some(format!("{current_bytes} swappiness=0"))
    } else {
        Some(current_bytes.to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MemSnapshot {
    total: u64,
    cached: u64,
    anon: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ActiveReclaimPlan {
    file: u64,
    anon: u64,
}

fn parse_meminfo_kib(meminfo: &str, key: &str) -> Option<u64> {
    meminfo.lines().find_map(|line| {
        let rest = line.strip_prefix(key)?;
        rest.split_whitespace()
            .next()?
            .parse::<u64>()
            .ok()?
            .checked_mul(KIB)
    })
}

fn parse_mem_snapshot(meminfo: &str) -> Option<MemSnapshot> {
    let total = parse_meminfo_kib(meminfo, "MemTotal:")?;
    let cached = parse_meminfo_kib(meminfo, "Cached:").unwrap_or(0);
    let anon = parse_meminfo_kib(meminfo, "AnonPages:").unwrap_or(0);
    Some(MemSnapshot { total, cached, anon })
}

/// Decides how much cold file cache and cold anonymous memory to reclaim during
/// one gentle active-browser pass. Pure logic for unit testing.
fn plan_active_browser_reclaim(mem: MemSnapshot) -> ActiveReclaimPlan {
    let file = if mem.cached > ACTIVE_CACHE_TRIGGER_BYTES {
        mem.cached.saturating_sub(ACTIVE_CACHE_KEEP_BYTES)
    } else {
        0
    };
    let anon_trigger = mem.total.saturating_mul(ACTIVE_ANON_TRIGGER_PCT) / 100;
    let anon_excess = mem.anon.saturating_sub(anon_trigger);
    let anon = if anon_excess >= ACTIVE_ANON_MIN_STEP_BYTES {
        (anon_excess / 2).clamp(ACTIVE_ANON_MIN_STEP_BYTES, ACTIVE_ANON_STEP_CAP_BYTES)
    } else {
        0
    };
    ActiveReclaimPlan { file, anon }
}

#[cfg(test)]
#[path = "reclaim_tests.rs"]
mod tests;
