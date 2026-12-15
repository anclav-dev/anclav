//! Unit tests for host resource pressure parsers, hysteresis, `severe_since`,
//! and heaviest-profile ranking (`host_pressure.rs`).

use super::probe::{
    CpuSample, DiskSpace, MemInfo, MemoryPsi, MemorySample, PressureSample, parse_linux_cpu_psi,
    parse_linux_loadavg, parse_linux_meminfo, parse_linux_memory_psi, parse_macos_loadavg,
    parse_macos_vm_pressure, select_heaviest_profiles,
};
use super::{
    GIB, HeavyMachineView, HostPressureView, MIB, PressureLevel, PressureState, SevereSinceView,
    cache_wall_fresh, classify_disk, classify_linux_memory,
};

fn machine(id: &str, name: &str, mem_mib: u64, cpu_percent: Option<f64>) -> HeavyMachineView {
    HeavyMachineView {
        id: id.to_owned(),
        name: name.to_owned(),
        memory_bytes: mem_mib * MIB,
        cpu_percent,
    }
}

#[test]
fn parses_macos_sysctl_memory_pressure_and_loadavg() {
    assert_eq!(parse_macos_vm_pressure("1\n"), Some(PressureLevel::None));
    assert_eq!(parse_macos_vm_pressure(" 2 \n"), Some(PressureLevel::Elevated));
    assert_eq!(parse_macos_vm_pressure("4"), Some(PressureLevel::Severe));
    assert_eq!(parse_macos_vm_pressure("0"), None);
    assert_eq!(parse_macos_vm_pressure("3"), None);
    assert_eq!(parse_macos_vm_pressure(""), None);
    assert_eq!(parse_macos_vm_pressure("invalid"), None);

    let load = parse_macos_loadavg("{ 2.14 1.98 1.72 }\n").unwrap();
    assert!((load - 2.14).abs() < 1e-9, "{load}");
    let compact = parse_macos_loadavg("{0.75 0.50 0.25}").unwrap();
    assert!((compact - 0.75).abs() < 1e-9, "{compact}");
    let comma_locale = parse_macos_loadavg("{ 2,14 1,98 1,72 }\n").unwrap();
    assert!((comma_locale - 2.14).abs() < 1e-9, "{comma_locale}");
    assert_eq!(parse_macos_loadavg("{ }"), None);
    assert_eq!(parse_macos_loadavg("{ -1.0 0.5 0.2 }"), None);
    assert_eq!(parse_macos_loadavg("{ NaN 0.5 0.2 }"), None);
}

#[test]
fn parses_linux_psi_meminfo_and_loadavg() {
    let mem_psi = "\
some avg10=22.50 avg60=10.00 avg300=4.00 total=123456
full avg10=11.25 avg60=3.50 avg300=1.00 total=45678
";
    assert_eq!(
        parse_linux_memory_psi(mem_psi),
        Some(MemoryPsi {
            some_avg10: 22.5,
            full_avg10: 11.25,
        })
    );
    assert_eq!(parse_linux_memory_psi("unrelated line\n"), None);

    let cpu_psi = "some avg10=15.00 avg60=28.75 avg300=12.00 total=987654\n";
    let avg60 = parse_linux_cpu_psi(cpu_psi).unwrap();
    assert!((avg60 - 28.75).abs() < 1e-9, "{avg60}");
    assert_eq!(parse_linux_cpu_psi("full avg60=50.00\n"), None);

    let meminfo = "\
MemTotal:       16384000 kB
MemFree:          512000 kB
MemAvailable:    1024000 kB
Buffers:           64000 kB
";
    assert_eq!(
        parse_linux_meminfo(meminfo),
        Some(MemInfo {
            total_kib: 16_384_000,
            available_kib: 1_024_000,
        })
    );
    assert_eq!(parse_linux_meminfo("MemTotal: 0 kB\nMemAvailable: 0 kB\n"), None);
    assert_eq!(parse_linux_meminfo("MemTotal: 1000 kB\n"), None);

    let linux_load = parse_linux_loadavg("1.52 1.18 0.94 2/543 12345\n").unwrap();
    assert!((linux_load - 1.52).abs() < 1e-9, "{linux_load}");
    assert_eq!(parse_linux_loadavg(""), None);
}

#[test]
fn linux_memory_thresholds_and_hysteresis_prevent_flapping() {
    let mem = |avail_pct_x10: u64| {
        Some(MemInfo {
            total_kib: 1_000_000,
            available_kib: avail_pct_x10 * 1000,
        })
    };
    let psi = |some_avg10, full_avg10| {
        Some(MemoryPsi {
            some_avg10,
            full_avg10,
        })
    };

    // MemAvailable < 5% enters Severe; 5.5% (< 6.5%) stays Severe; 7% drops to Elevated.
    assert_eq!(
        classify_linux_memory(PressureLevel::None, None, mem(45)),
        PressureLevel::Severe
    );
    assert_eq!(
        classify_linux_memory(PressureLevel::Severe, None, mem(55)),
        PressureLevel::Severe
    );
    assert_eq!(
        classify_linux_memory(PressureLevel::Severe, None, mem(70)),
        PressureLevel::Elevated
    );
    // 11% (< 12%) holds Elevated; 12.5% clears to None.
    assert_eq!(
        classify_linux_memory(PressureLevel::Elevated, None, mem(110)),
        PressureLevel::Elevated
    );
    assert_eq!(
        classify_linux_memory(PressureLevel::Elevated, None, mem(125)),
        PressureLevel::None
    );

    // PSI full avg10 >= 10 enters Severe; holds at 7.0; clears below 6.0.
    assert_eq!(
        classify_linux_memory(PressureLevel::None, psi(15.0, 10.5), mem(400)),
        PressureLevel::Severe
    );
    assert_eq!(
        classify_linux_memory(PressureLevel::Severe, psi(15.0, 7.0), mem(400)),
        PressureLevel::Severe
    );
    assert_eq!(
        classify_linux_memory(PressureLevel::Severe, psi(15.0, 5.0), mem(400)),
        PressureLevel::Elevated
    );
    assert_eq!(
        classify_linux_memory(PressureLevel::Elevated, psi(11.0, 0.0), mem(400)),
        PressureLevel::None
    );
}

#[test]
fn disk_thresholds_and_hysteresis_prevent_flapping_at_4gib_and_percent_bounds() {
    let space = |total_gib: u64, free_mib: u64| {
        Some(DiskSpace {
            total_bytes: total_gib * GIB,
            free_bytes: free_mib * MIB,
        })
    };

    // 100 GiB volume: < 4 GiB enters Severe.
    let mut lvl = classify_disk(PressureLevel::None, space(100, 3900));
    assert_eq!(lvl, PressureLevel::Severe);
    // Bouncing just above 4 GiB (4.1 GiB, 4.9 GiB) must NOT flap out of Severe.
    lvl = classify_disk(lvl, space(100, 4200));
    assert_eq!(lvl, PressureLevel::Severe);
    lvl = classify_disk(lvl, space(100, 5000));
    assert_eq!(lvl, PressureLevel::Severe);
    // Clearing >= 5 GiB and >= 5% drops to Elevated (still < 10 GiB).
    lvl = classify_disk(lvl, space(100, 5120));
    assert_eq!(lvl, PressureLevel::Elevated);
    // Between 10 GiB and 12 GiB stays Elevated; >= 12 GiB clears to None.
    lvl = classify_disk(lvl, space(100, 11 * 1024));
    assert_eq!(lvl, PressureLevel::Elevated);
    lvl = classify_disk(lvl, space(100, 12 * 1024));
    assert_eq!(lvl, PressureLevel::None);

    // 1000 GiB volume: percentage rules apply even when free > 10 GiB.
    let mut big = classify_disk(PressureLevel::None, space(1000, 35 * 1024)); // 3.5% < 4%
    assert_eq!(big, PressureLevel::Severe);
    big = classify_disk(big, space(1000, 45 * 1024)); // 4.5% < 5% -> holds Severe
    assert_eq!(big, PressureLevel::Severe);
    big = classify_disk(big, space(1000, 55 * 1024)); // 5.5% >= 5%, < 8% -> Elevated
    assert_eq!(big, PressureLevel::Elevated);
    big = classify_disk(big, space(1000, 95 * 1024)); // 9.5% < 10% -> holds Elevated
    assert_eq!(big, PressureLevel::Elevated);
    big = classify_disk(big, space(1000, 105 * 1024)); // 10.5% >= 10% -> None
    assert_eq!(big, PressureLevel::None);

    // Zero-size synthetic/pseudo volume must never trigger disk pressure.
    let zero = Some(DiskSpace {
        total_bytes: 0,
        free_bytes: 0,
    });
    assert_eq!(classify_disk(PressureLevel::None, zero), PressureLevel::None);
    assert_eq!(classify_disk(PressureLevel::Severe, zero), PressureLevel::None);
}

#[test]
fn cpu_requires_two_consecutive_severe_samples_and_tracks_severe_since_lifecycle() {
    let mut state = PressureState::default();
    let sample_cpu = |load: f64, vmm: Option<f64>| PressureSample {
        cpu: CpuSample {
            psi_some_avg60: None,
            load_per_core: Some(load),
            vmm_cpu_percent: vmm,
        },
        ..PressureSample::default()
    };

    // Single brief compile spike (load/core = 2.6) stays Elevated; no severe_since.
    let v1 = state.apply(sample_cpu(2.6, None), 1_000);
    assert_eq!(v1.cpu, PressureLevel::Elevated);
    assert_eq!(v1.severe_since.cpu, None);

    // Next poll drops back to calm -> spike never triggered Severe.
    let v2 = state.apply(sample_cpu(0.4, None), 6_000);
    assert_eq!(v2.cpu, PressureLevel::None);
    assert_eq!(v2.severe_since.cpu, None);

    // Sustained overload: poll 1 is Elevated, poll 2 confirms Severe at t=15_000.
    let v3 = state.apply(sample_cpu(2.4, None), 10_000);
    assert_eq!(v3.cpu, PressureLevel::Elevated);
    assert_eq!(v3.severe_since.cpu, None);

    let v4 = state.apply(sample_cpu(2.3, None), 15_000);
    assert_eq!(v4.cpu, PressureLevel::Severe);
    assert_eq!(v4.severe_since.cpu, Some(15_000));

    // Hysteresis band (1.9 >= 1.8 clear) holds Severe and preserves original severe_since.
    let v5 = state.apply(sample_cpu(1.9, None), 20_000);
    assert_eq!(v5.cpu, PressureLevel::Severe);
    assert_eq!(v5.severe_since.cpu, Some(15_000));

    // Dropping below 1.8 clears Severe and resets severe_since.cpu.
    let v6 = state.apply(sample_cpu(1.5, None), 25_000);
    assert_eq!(v6.cpu, PressureLevel::Elevated);
    assert_eq!(v6.severe_since.cpu, None);

    // VMM CPU share >= 92% also confirms Severe after 2 consecutive samples.
    let v7 = state.apply(sample_cpu(0.5, Some(94.0)), 30_000);
    assert_eq!(v7.cpu, PressureLevel::Elevated);
    let v8 = state.apply(sample_cpu(0.5, Some(93.0)), 35_000);
    assert_eq!(v8.cpu, PressureLevel::Severe);
    assert_eq!(v8.severe_since.cpu, Some(35_000));

    // Linux PSI CPU `some avg60` takes precedence when present (>= 25 elevated, >= 50 severe).
    let mut psi_state = PressureState::default();
    let sample_psi = |avg60: f64| PressureSample {
        cpu: CpuSample {
            psi_some_avg60: Some(avg60),
            load_per_core: None,
            vmm_cpu_percent: None,
        },
        ..PressureSample::default()
    };
    assert_eq!(
        psi_state.apply(sample_psi(26.0), 1_000).cpu,
        PressureLevel::Elevated
    );
    assert_eq!(
        psi_state.apply(sample_psi(55.0), 6_000).cpu,
        PressureLevel::Elevated
    );
    assert_eq!(
        psi_state.apply(sample_psi(52.0), 11_000).cpu,
        PressureLevel::Severe
    );
}

#[test]
fn sleep_wake_expires_wall_cache_and_resets_stale_cpu_severe_streak() {
    // Wall-clock freshness expires after CACHE_TTL_MS or if clock jumps backward.
    assert!(cache_wall_fresh(10_000, 14_999));
    assert!(!cache_wall_fresh(10_000, 15_000));
    assert!(!cache_wall_fresh(10_000, 9_500));

    let mut state = PressureState::default();
    let hot = || PressureSample {
        cpu: CpuSample {
            psi_some_avg60: None,
            load_per_core: Some(2.6),
            vmm_cpu_percent: None,
        },
        ..PressureSample::default()
    };

    // Sample 1 at t=1_000 sets streak=1 (Elevated).
    assert_eq!(state.apply(hot(), 1_000).cpu, PressureLevel::Elevated);
    // After >60s hidden/sleep gap (t=62_000), streak resets so a single spike stays Elevated.
    let after_gap = state.apply(hot(), 62_000);
    assert_eq!(after_gap.cpu, PressureLevel::Elevated);
    assert_eq!(after_gap.severe_since.cpu, None);
    // Backward clock jump also resets streak.
    let after_rewind = state.apply(hot(), 50_000);
    assert_eq!(after_rewind.cpu, PressureLevel::Elevated);
    assert_eq!(after_rewind.severe_since.cpu, None);
    // Next prompt sample (within 60s) now confirms Severe.
    let confirmed = state.apply(hot(), 55_000);
    assert_eq!(confirmed.cpu, PressureLevel::Severe);
    assert_eq!(confirmed.severe_since.cpu, Some(55_000));
}

#[test]
fn tracks_independent_severe_since_and_populates_disk_free_only_under_pressure() {
    let mut state = PressureState::default();

    // Healthy disk -> disk_free_bytes omitted.
    let calm = state.apply(
        PressureSample {
            memory: MemorySample::Direct(PressureLevel::None),
            disk: Some(DiskSpace {
                total_bytes: 200 * GIB,
                free_bytes: 80 * GIB,
            }),
            ..PressureSample::default()
        },
        1_000,
    );
    assert_eq!(calm.disk, PressureLevel::None);
    assert_eq!(calm.disk_free_bytes, None);
    assert_eq!(calm.severe_since, SevereSinceView::default());

    // Memory enters Severe at t=2_000; disk enters Severe at t=2_000 with coarse free bytes.
    let both = state.apply(
        PressureSample {
            memory: MemorySample::Direct(PressureLevel::Severe),
            disk: Some(DiskSpace {
                total_bytes: 100 * GIB,
                free_bytes: 3 * GIB + 100 * MIB,
            }),
            ..PressureSample::default()
        },
        2_000,
    );
    assert_eq!(both.memory, PressureLevel::Severe);
    assert_eq!(both.disk, PressureLevel::Severe);
    assert_eq!(both.disk_free_bytes, Some(3 * GIB + 64 * MIB));
    assert_eq!(both.severe_since.memory, Some(2_000));
    assert_eq!(both.severe_since.disk, Some(2_000));
    assert_eq!(both.severe_since.cpu, None);

    // Memory recovers at t=8_000 while disk stays Severe -> memory cleared, disk preserved.
    let disk_only = state.apply(
        PressureSample {
            memory: MemorySample::Direct(PressureLevel::None),
            disk: Some(DiskSpace {
                total_bytes: 100 * GIB,
                free_bytes: 4 * GIB + 200 * MIB,
            }),
            ..PressureSample::default()
        },
        8_000,
    );
    assert_eq!(disk_only.severe_since.memory, None);
    assert_eq!(disk_only.severe_since.disk, Some(2_000));
}

#[test]
fn heaviest_profiles_sorts_by_ram_or_cpu_and_caps_at_three() {
    let profiles = vec![
        machine("p1", "Alpha", 1024, Some(82.0)),
        machine("p2", "Beta", 4096, Some(10.0)),
        machine("p3", "Gamma", 2048, Some(45.0)),
        machine("p4", "Delta", 3072, None),
    ];

    // Both memory and cpu None -> always empty.
    assert!(select_heaviest_profiles(PressureLevel::None, PressureLevel::None, profiles.clone()).is_empty());

    // Memory pressure >= CPU pressure -> sort by memory_bytes desc, top 3.
    let by_ram = select_heaviest_profiles(PressureLevel::Severe, PressureLevel::Elevated, profiles.clone());
    let ram_ids: Vec<&str> = by_ram.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ram_ids, vec!["p2", "p4", "p3"]);

    // CPU pressure > Memory pressure -> sort by cpu_percent desc (None last), top 3.
    let by_cpu = select_heaviest_profiles(PressureLevel::Elevated, PressureLevel::Severe, profiles);
    let cpu_ids: Vec<&str> = by_cpu.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(cpu_ids, vec!["p1", "p3", "p2"]);
}

#[test]
fn json_contract_matches_exact_camel_case_and_snake_case_schema() {
    let view = HostPressureView {
        memory: PressureLevel::Elevated,
        cpu: PressureLevel::None,
        disk: PressureLevel::Severe,
        disk_free_bytes: Some(3 * GIB),
        heaviest_profiles: vec![
            machine("a", "Work", 2048, Some(12.5)),
            machine("b", "Build", 1024, None),
        ],
        severe_since: SevereSinceView {
            memory: None,
            cpu: None,
            disk: Some(1_700_000_000_000),
        },
    };
    let json = serde_json::to_value(&view).unwrap();
    assert_eq!(json["memory"], "elevated");
    assert_eq!(json["cpu"], "none");
    assert_eq!(json["disk"], "severe");
    assert_eq!(json["diskFreeBytes"], 3 * GIB);
    assert_eq!(json["heaviestProfiles"][0]["memoryBytes"], 2048 * MIB);
    assert_eq!(json["heaviestProfiles"][0]["cpuPercent"], 12.5);
    assert!(json["heaviestProfiles"][1].get("cpuPercent").is_none());
    assert!(json["severeSince"].get("memory").is_none());
    assert!(json["severeSince"].get("cpu").is_none());
    assert_eq!(json["severeSince"]["disk"], 1_700_000_000_000_u64);
}
