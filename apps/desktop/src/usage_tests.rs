//! Unit tests for the usage meter: CPU shares over windows and cores.

use super::*;

#[test]
fn cpu_is_normalized_across_logical_cores_and_clamped() {
    // 20 % of 1 core on a 10-core host is 2.0 % of total CPU.
    let ten_core = cpu_percent(Duration::from_millis(10), 0.05, 10.0).unwrap();
    assert!((ten_core - 2.0).abs() < 1e-9, "{ten_core}");

    // 100 % of 1 core on a 10-core host is 10.0 % of total CPU.
    let full_one_core = cpu_percent(Duration::from_millis(50), 0.05, 10.0).unwrap();
    assert!((full_one_core - 10.0).abs() < 1e-9, "{full_one_core}");

    // Oversubscribed spikes clamp cleanly at 100.0 %.
    let clamped = cpu_percent(Duration::from_millis(1200), 0.1, 10.0).unwrap();
    assert!((clamped - 100.0).abs() < 1e-9, "{clamped}");

    // Zero, negative, or non-finite inputs return None (never leak NaN/inf).
    assert_eq!(cpu_percent(Duration::from_millis(10), 0.0, 10.0), None);
    assert_eq!(cpu_percent(Duration::from_millis(10), f64::NAN, 10.0), None);
    assert_eq!(cpu_percent(Duration::from_millis(10), f64::INFINITY, 10.0), None);
    assert_eq!(cpu_percent(Duration::from_millis(10), 0.05, f64::NAN), None);
    assert_eq!(cpu_percent(Duration::from_millis(10), 0.05, f64::INFINITY), None);
    assert_eq!(cpu_percent(Duration::from_millis(10), 0.05, 0.0), None);

    // Non-finite cores in UsageMeter::with_cores fall back cleanly to 1.0.
    assert!((UsageMeter::with_cores(f64::NAN).cores - 1.0).abs() < 1e-9);
    assert!((UsageMeter::with_cores(f64::INFINITY).cores - 1.0).abs() < 1e-9);
    assert!((UsageMeter::with_cores(0.0).cores - 1.0).abs() < 1e-9);

    // Live meter on a 10-core host normalizes elapsed CPU time and forgets ended pids.
    let meter = UsageMeter::with_cores(10.0);
    let at = |cpu_ms| ProcessUsage {
        footprint: 7,
        cpu: Duration::from_millis(cpu_ms),
        started: Some(SystemTime::now()),
    };
    let first = meter.view(1, at(100));
    assert_eq!((first.memory, first.cpu), (7, None));
    std::thread::sleep(Duration::from_millis(50));
    let second = meter.view(1, at(125)).cpu.unwrap();
    assert!(second > 1.0 && second <= 5.0, "{second}");
    meter.keep_only(&[]);
    assert_eq!(meter.view(1, at(200)).cpu, None, "forgotten");
}

#[test]
fn a_share_over_a_window_longer_than_the_limit_is_unknown() {
    let at = |cpu_ms| ProcessUsage {
        footprint: 7,
        cpu: Duration::from_millis(cpu_ms),
        started: None,
    };
    let meter = UsageMeter::with_max_window(Duration::from_millis(30));
    assert_eq!(meter.view(1, at(100)).cpu, None, "first read");
    std::thread::sleep(Duration::from_millis(60));
    assert_eq!(meter.view(1, at(200)).cpu, None, "read long ago: not now");
    assert!(
        meter.view(1, at(201)).cpu.is_some(),
        "the next fresh read has one"
    );
}

#[test]
fn a_sum_has_a_cpu_share_when_any_part_has_one_and_clamps_to_hundred() {
    let a = UseView {
        memory: 1,
        cpu: Some(2.0),
        up: Some(5),
    };
    let b = UseView {
        memory: 3,
        ..UseView::default()
    };
    assert_eq!(
        a.add(b),
        UseView {
            memory: 4,
            cpu: Some(2.0),
            up: None,
        }
    );
    let hot = UseView {
        memory: 10,
        cpu: Some(70.0),
        up: None,
    };
    assert_eq!(hot.add(hot).cpu, Some(100.0));
    let nan = UseView {
        memory: 5,
        cpu: Some(f64::NAN),
        up: None,
    };
    assert_eq!(nan.add(a).cpu, Some(2.0));
    assert_eq!(nan.add(nan).cpu, None);
}

#[test]
fn usage_reads_running_local_ids_from_initialized_machines_cache_without_disk_scan() {
    use anclav_app::RuntimeStatus;
    use anclav_domain::{Location, ServerId};
    use anclav_store_fs::{Layout, ProgramDirs, Vault};
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let vault = Vault::for_tests(&layout, ProgramDirs::only(Vec::new()));
    let core = Core::new(
        layout,
        vault,
        std::path::PathBuf::new(),
        std::path::PathBuf::new(),
    );
    let mut rng = StdRng::seed_from_u64(11);
    let disk_profile = core.profile_service().create("OnDisk", &mut rng).unwrap();

    let machines = Machines::default();
    // Before rows are initialized, falls back to profile_service().list().
    assert_eq!(
        local_profile_ids(&core, &machines).unwrap(),
        vec![disk_profile.id.clone()]
    );

    // Once rows are initialized, usage reads strictly from the in-memory cache
    // and filters out stopped and server profiles without scanning disk.
    let running_local = crate::views::tests::profile("cached-run");
    let stopped_local = crate::views::tests::profile("cached-stop");
    let mut running_server = crate::views::tests::profile("cached-srv");
    running_server.location = Location::Server(ServerId::generate(&mut rng));
    let running_status = RuntimeStatus::Running {
        phase: anclav_app::MachinePhase::Ready,
        applied_revision: Some(1),
        error: None,
        exit: None,
        identity: None,
        network: None,
        projects: Vec::new(),
        browser: None,
        install: None,
        outdated: false,
        memory_given_back: 0,
        reach: anclav_app::MachineReach::Local,
        ports: vec![],
        idle: None,
        tool_asks_seq: 0,
        tool_runs_seq: 0,
    };
    let stopped_status = RuntimeStatus::Stopped {
        last: None,
        applied_revision: None,
        error: None,
        idle: false,
    };
    machines.seed_rows_for_tests(vec![
        (
            running_local.id.to_string(),
            machines.row_for_tests(&running_local, Ok(running_status.clone())),
        ),
        (
            stopped_local.id.to_string(),
            machines.row_for_tests(&stopped_local, Ok(stopped_status)),
        ),
        (
            running_server.id.to_string(),
            machines.row_for_tests(&running_server, Ok(running_status)),
        ),
    ]);
    assert_eq!(
        local_profile_ids(&core, &machines).unwrap(),
        vec![running_local.id]
    );
}

#[test]
fn every_running_machine_keeps_its_history_whether_a_page_shows_it_or_not() {
    let meter = UsageMeter::with_cores(4.0);
    let usage = |cpu_ms| ProcessUsage {
        footprint: 1_000,
        cpu: Duration::from_millis(cpu_ms),
        started: None,
    };
    let t0 = Instant::now();
    for (i, ms) in [0u64, 2_000, 4_000].into_iter().enumerate() {
        let at = history::When {
            mono: t0 + Duration::from_millis(ms),
            wall_ms: 1_000_000 + ms,
        };
        let n = u64::try_from(i).unwrap_or(0);
        // The sampler reads both: the one a page shows and the one none shows.
        meter.keep(
            vec![
                ("shown".into(), 1, usage(n * 100)),
                ("hidden".into(), 2, usage(n * 50)),
            ],
            at,
        );
    }
    let now = t0 + Duration::from_secs(4);
    let now_wall = 1_004_000;
    assert_eq!(meter.history.of(Some("hidden"), now, now_wall).len(), 3);
    assert_eq!(meter.history.of(Some("shown"), now, now_wall).len(), 3);
    assert_eq!(meter.history.of(None, now, now_wall).len(), 3, "and their sum");
    meter.keep(
        vec![("shown".into(), 1, usage(400))],
        history::When {
            mono: now + Duration::from_secs(2),
            wall_ms: 1_006_000,
        },
    );
    assert!(
        meter.history.of(Some("hidden"), now, 0).is_empty(),
        "a machine that stopped is forgotten"
    );
}

#[test]
fn micro_window_reads_return_cached_sample_without_corrupting_cpu() {
    let meter = UsageMeter::with_cores(4.0);
    let t0 = Instant::now();
    let when = |ms: u64| history::When {
        mono: t0 + Duration::from_millis(ms),
        wall_ms: 1_000_000 + ms,
    };
    let usage = |cpu_ms| ProcessUsage {
        footprint: 2_000,
        cpu: Duration::from_millis(cpu_ms),
        started: None,
    };
    let mut reads = 0usize;
    let first = meter
        .sample_with(
            || when(0),
            || {
                reads += 1;
                Ok(vec![("p1".into(), 42, usage(100))])
            },
        )
        .unwrap();
    assert_eq!(reads, 1);
    assert_eq!(first["p1"].cpu, None);

    // 2 s later: 400 ms CPU on 4 cores = 5.0 %.
    let second = meter
        .sample_with(
            || when(2_000),
            || {
                reads += 1;
                Ok(vec![("p1".into(), 42, usage(500))])
            },
        )
        .unwrap();
    assert_eq!(reads, 2);
    let pct = second["p1"].cpu.unwrap();
    assert!((pct - 5.0).abs() < 1e-6, "{pct}");

    // 5 ms later (concurrent UI poll): cached result returned, read_now skipped.
    let cached = meter
        .sample_with(
            || when(2_005),
            || {
                reads += 1;
                Ok(vec![("p1".into(), 42, usage(505))])
            },
        )
        .unwrap();
    assert_eq!(reads, 2, "within MIN_STEP must reuse cache");
    assert_eq!(cached, second);
}

#[test]
fn sampler_records_final_zero_on_running_to_idle_and_prunes_dead_vmm_pids() {
    let meter = UsageMeter::with_cores(4.0);
    let t0 = Instant::now();
    let when = |ms: u64| history::When {
        mono: t0 + Duration::from_millis(ms),
        wall_ms: 1_000_000 + ms,
    };
    let usage = |cpu_ms, mem| ProcessUsage {
        footprint: mem,
        cpu: Duration::from_millis(cpu_ms),
        started: None,
    };
    // Seed app's own reading separately from VMM PIDs.
    let _ = meter.view_own(usage(10, 500));
    std::thread::sleep(Duration::from_millis(15));

    let mut had_running = false;
    sampler_step(&mut had_running, true, || {
        meter.sample_with(|| when(0), || Ok(vec![("a".into(), 101, usage(100, 1_000))]))
    });
    assert!(had_running);
    assert!(meter.last.lock().unwrap().contains_key(&101));

    // A short cached tick (< MIN_STEP) keeps had_running true until the real zero lands.
    sampler_step(&mut had_running, false, || {
        meter.sample_with(|| when(300), || Ok(Vec::new()))
    });
    assert!(had_running, "cached non-empty read must not drop zero reset");

    // Next tick (>= MIN_STEP) with no machines running records the final zero and prunes PIDs.
    sampler_step(&mut had_running, false, || {
        meter.sample_with(|| when(2_000), || Ok(Vec::new()))
    });
    assert!(!had_running);
    assert!(meter.last.lock().unwrap().is_empty(), "dead VMM PID pruned");
    assert!(
        meter
            .history
            .of(Some("a"), t0 + Duration::from_secs(2), 1_002_000)
            .is_empty()
    );
    let totals = meter.history.of(None, t0 + Duration::from_secs(2), 1_002_000);
    assert_eq!(totals.last().map(|s| (s.memory, s.cpu)), Some((0, Some(0.0))));
    // App's own PID reading survived VMM pruning and still yields a CPU share.
    assert!(meter.view_own(usage(20, 500)).cpu.is_some());

    // Subsequent idle tick does not poll again.
    let mut polled = false;
    sampler_step(&mut had_running, false, || {
        polled = true;
        Ok(BTreeMap::new())
    });
    assert!(!polled);
}
