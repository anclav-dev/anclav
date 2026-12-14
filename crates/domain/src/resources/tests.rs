use super::*;

const GIB: u32 = MIB_PER_GIB;
const LIMITS: ResourceLimits = ResourceLimits {
    max_cores: 10,
    max_memory_mib: 16384,
    comfortable_memory_mib: 12288,
    max_disk_mib: 460 * GIB,
    comfortable_disk_mib: 200 * GIB,
};

#[test]
fn sizes_outside_the_host_limits_are_rejected() {
    let mut r = Resources {
        cores: 11,
        ..Resources::default()
    };
    assert_eq!(r.validate(LIMITS), Err(ResourceError::Cores { max: 10 }));
    r.cores = 2;
    r.memory_mib = 256;
    assert!(matches!(r.validate(LIMITS), Err(ResourceError::Memory { .. })));
    r.memory_mib = 2048;
    r.disk_mib = 4 * GIB;
    assert!(matches!(r.validate(LIMITS), Err(ResourceError::Disk { .. })));
}

#[test]
fn the_offered_sizes_are_the_ones_accepted() {
    let sizes = LIMITS.sizes();
    for (cores, memory_mib, disk_mib) in [
        (1, sizes.min_memory_mib, sizes.min_disk_mib),
        (sizes.max_cores, sizes.max_memory_mib, sizes.max_disk_mib),
    ] {
        let r = Resources {
            cores,
            memory_mib,
            disk_mib,
        };
        assert_eq!(r.validate(LIMITS), Ok(()));
    }
    let small = Resources {
        disk_mib: sizes.min_disk_mib - 1,
        ..Resources::default()
    };
    assert!(small.validate(LIMITS).is_err());
}

#[test]
fn a_small_host_caps_the_defaults() {
    let small = ResourceLimits {
        max_cores: 2,
        max_memory_mib: 2048,
        comfortable_memory_mib: 1536,
        max_disk_mib: 100 * GIB,
        comfortable_disk_mib: 50 * GIB,
    };
    let r = Resources::default().within(small);
    assert_eq!((r.cores, r.memory_mib), (2, 2048));
    assert_eq!(Resources::default().within(small).disk_mib, DEFAULT_DISK_MIB);
    let odd = Resources {
        cores: 64,
        memory_mib: 1,
        disk_mib: 128 * GIB,
    };
    let r = odd.within(LIMITS);
    assert_eq!(
        (r.cores, r.memory_mib, r.disk_mib),
        (10, MIN_MEMORY_MIB, 128 * GIB)
    );
    let tiny = ResourceLimits {
        max_disk_mib: 3 * GIB,
        comfortable_disk_mib: GIB,
        ..LIMITS
    };
    assert_eq!(Resources::default().within(tiny).disk_mib, MIN_DISK_MIB);
    assert_eq!(r.validate(LIMITS), Ok(()));
}

#[test]
fn all_the_memory_is_accepted_and_only_the_part_above_comfort_warns() {
    let all = Resources {
        memory_mib: LIMITS.max_memory_mib,
        ..Resources::default()
    };
    assert_eq!(all.validate(LIMITS), Ok(()));
    assert!(LIMITS.memory_above_comfortable(12289));
    assert!(!LIMITS.memory_above_comfortable(12288));
    assert_eq!(
        all.warnings(LIMITS),
        vec![ResourceWarning::MemoryAboveComfortable {
            comfortable_mib: 12288
        }]
    );
    assert!(Resources::default().warnings(LIMITS).is_empty());
    let over = Resources {
        memory_mib: LIMITS.max_memory_mib + 1,
        ..Resources::default()
    };
    assert!(matches!(over.validate(LIMITS), Err(ResourceError::Memory { .. })));
}

#[test]
fn every_core_warns_and_fewer_do_not() {
    assert!(LIMITS.is_all_cores(10));
    assert!(!LIMITS.is_all_cores(9));
    let all = Resources {
        cores: 10,
        ..Resources::default()
    };
    assert_eq!(all.warnings(LIMITS), vec![ResourceWarning::AllCores]);
}

#[test]
fn the_disk_goes_up_to_the_volume_and_only_the_part_above_free_space_warns() {
    let sizes = LIMITS.sizes();
    assert_eq!(sizes.max_disk_mib, 460 * GIB);
    assert_eq!(sizes.comfortable_disk_mib, 200 * GIB);
    let at = |disk_mib| Resources {
        disk_mib,
        ..Resources::default()
    };
    assert_eq!(at(460 * GIB).validate(LIMITS), Ok(()));
    assert_eq!(
        at(460 * GIB + 1).validate(LIMITS),
        Err(ResourceError::Disk {
            min: MIN_DISK_MIB,
            max: 460 * GIB
        })
    );
    assert!(LIMITS.disk_above_free(200 * GIB + 1));
    assert!(!LIMITS.disk_above_free(200 * GIB));
    assert!(at(200 * GIB).warnings(LIMITS).is_empty());
    assert_eq!(
        at(460 * GIB).warnings(LIMITS),
        vec![ResourceWarning::DiskAboveFree { free_mib: 200 * GIB }]
    );
    assert_eq!(at(100_000).validate(LIMITS), Ok(()));
    assert_eq!(
        at(MIN_DISK_MIB - 1).validate(LIMITS),
        Err(ResourceError::Disk {
            min: MIN_DISK_MIB,
            max: 460 * GIB
        })
    );
}

#[test]
fn a_disk_that_exists_stays_valid_on_a_smaller_volume() {
    let big = Resources {
        disk_mib: 1024 * GIB,
        ..Resources::default()
    };
    assert!(big.validate(LIMITS).is_err());
    assert_eq!(big.validate(LIMITS.keeping_disk(1024 * GIB)), Ok(()));
    assert_eq!(LIMITS.keeping_disk(100 * GIB), LIMITS);
}

#[test]
fn recommended_scales_with_hardware_and_never_warns_when_comfortable() {
    let cases = [
        // (max_cores, max_mem_gib, comfortable_mem_gib, free_disk_gib, expected (cores, mem_gib, disk_gib))
        (2, 2, 1, 20, (1, 1, 16)),
        (4, 8, 6, 40, (2, 2, 16)),
        (6, 16, 12, 80, (2, 4, 32)),
        (8, 16, 12, 160, (4, 4, 64)),
        (10, 24, 18, 200, (4, 6, 64)),
        (12, 32, 24, 300, (6, 8, 128)),
        (14, 36, 27, 500, (6, 8, 128)),
        (16, 48, 36, 600, (8, 12, 256)),
        (24, 64, 48, 1000, (8, 16, 256)),
        (32, 128, 96, 2000, (8, 16, 256)),
    ];
    for (cores, mem_gib, comf_mem_gib, free_gib, (exp_cores, exp_mem_gib, exp_disk_gib)) in cases {
        let lim = ResourceLimits {
            max_cores: cores,
            max_memory_mib: mem_gib * GIB,
            comfortable_memory_mib: comf_mem_gib * GIB,
            max_disk_mib: (free_gib * 2) * GIB,
            comfortable_disk_mib: free_gib * GIB,
        };
        let rec = Resources::recommended(lim);
        assert_eq!(
            (rec.cores, rec.memory_mib, rec.disk_mib),
            (exp_cores, exp_mem_gib * GIB, exp_disk_gib * GIB),
            "limits={lim:?}"
        );
        assert_eq!(rec.validate(lim), Ok(()), "valid for {lim:?}");
        assert!(
            rec.warnings(lim).is_empty(),
            "zero warnings for {lim:?}: {:?}",
            rec.warnings(lim)
        );
        assert_eq!(lim.sizes().recommended(), rec);
    }
}

#[test]
fn recommended_handles_tight_hosts_without_invalid_sizes() {
    let single_core = ResourceLimits {
        max_cores: 1,
        max_memory_mib: 1024,
        comfortable_memory_mib: 768,
        max_disk_mib: 20 * GIB,
        comfortable_disk_mib: 12 * GIB,
    };
    let rec = Resources::recommended(single_core);
    assert_eq!((rec.cores, rec.memory_mib, rec.disk_mib), (1, 768, 12 * GIB));
    assert_eq!(rec.validate(single_core), Ok(()));
    assert!(!single_core.memory_above_comfortable(rec.memory_mib));
    assert!(!single_core.disk_above_free(rec.disk_mib));

    let tight_disk = ResourceLimits {
        max_disk_mib: 12 * GIB,
        comfortable_disk_mib: 4 * GIB,
        ..LIMITS
    };
    let rec_tight = Resources::recommended(tight_disk);
    assert_eq!(rec_tight.disk_mib, MIN_DISK_MIB);
    assert_eq!(rec_tight.validate(tight_disk), Ok(()));

    let capped = LIMITS.capping_free_disk_bytes(40 * 1024 * 1024 * 1024);
    assert_eq!(capped.comfortable_disk_mib, 36 * GIB);
    assert_eq!(Resources::recommended(capped).disk_mib, 16 * GIB);
}
