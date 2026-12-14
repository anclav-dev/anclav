use super::*;

#[test]
fn skips_tiny_cgroups_and_keeps_active_browser_file_only() {
    assert_eq!(reclaim_request(0, false), None);
    assert_eq!(reclaim_request(4096, false), None);
    assert_eq!(reclaim_request(MIN_RECLAIM_BYTES - 1, true), None);
    assert_eq!(
        reclaim_request(MIN_RECLAIM_BYTES, false),
        Some(MIN_RECLAIM_BYTES.to_string())
    );
    assert_eq!(
        reclaim_request(64 * MIN_RECLAIM_BYTES, true),
        Some(format!("{} swappiness=0", 64 * MIN_RECLAIM_BYTES))
    );
}

#[test]
fn active_browser_planner_trims_file_cache_and_bounds_anon_compression() {
    let total = 4096 * MIB;
    // Light browsing: below both thresholds -> no work.
    assert_eq!(
        plan_active_browser_reclaim(MemSnapshot {
            total,
            cached: 160 * MIB,
            anon: 800 * MIB,
        }),
        ActiveReclaimPlan { file: 0, anon: 0 }
    );
    // Heavy file cache (832 MiB) with moderate anon (900 MiB < 25% of 4096 MiB = 1024 MiB) -> file-only trim, zero swap.
    assert_eq!(
        plan_active_browser_reclaim(MemSnapshot {
            total,
            cached: 832 * MIB,
            anon: 900 * MIB,
        }),
        ActiveReclaimPlan {
            file: 704 * MIB,
            anon: 0,
        }
    );
    // Heavy anon (2400 MiB > 25% of 4096 MiB = 1024 MiB) -> capped 192 MiB step.
    let plan = plan_active_browser_reclaim(MemSnapshot {
        total,
        cached: 512 * MIB,
        anon: 2400 * MIB,
    });
    assert_eq!(plan.file, 384 * MIB);
    assert_eq!(plan.anon, ACTIVE_ANON_STEP_CAP_BYTES);
}

#[test]
fn sums_fragmented_free_bytes_below_2mib_blocks() {
    let sample = "\
Node 0, zone      DMA   100   50   10   0   0   0   0   0   0   5   100
Node 0, zone   Normal     0    0    0   0   0   0   0   0 128  10    20
";
    // DMA: 100*4K + 50*8K + 10*16K = 960 KiB; Normal: 128*1 MiB = 128 MiB.
    // Order 9 (2 MiB) and 10 (4 MiB) are excluded.
    assert_eq!(fragmented_free_bytes(sample), 128 * MIB + 960 * KIB);
}

#[test]
fn parses_meminfo_snapshot() {
    let sample = "MemTotal:        4018496 kB\nMemFree:         1712208 kB\nCached:           803092 kB\nAnonPages:       1219580 kB\n";
    assert_eq!(
        parse_mem_snapshot(sample),
        Some(MemSnapshot {
            total: 4_018_496 * KIB,
            cached: 803_092 * KIB,
            anon: 1_219_580 * KIB,
        })
    );
}
