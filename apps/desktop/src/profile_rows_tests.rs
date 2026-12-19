use super::*;
use crate::views::Hardware;

fn row(id: &str, state: ProfileState) -> Row {
    row_at(id, state, true)
}

fn row_at(id: &str, state: ProfileState, local: bool) -> Row {
    Row {
        summary: ProfileSummary {
            id: id.into(),
            name: id.into(),
            state,
            stopped_idle: false,
            stop_reason: None,
            stop_battery_percent: None,
            exit: "none",
            hardware: Hardware {
                cpu: "",
                cores: 2,
                memory_mib: 2048,
            },
            projects: 0,
            exit_down: None,
            exit_hop: None,
            pin_mismatch: None,
            browser: crate::browser::BrowserView::default(),
            browser_cap: BrowserCap::NotInstalled,
            install: None,
            image_older: false,
            reach: None,
            unreachable_since: None,
            folder: None,
            icon: None,
            color: None,
            tags: Vec::new(),
            location: if local { "local" } else { "server" },
            runtime_mode: anclav_domain::ServerMode::MicroVm,
            server_name: None,
            disk_mib: 8192,
            last_used: None,
            persona_enabled: false,
            agents_enabled: true,
            vault_enabled: false,
            encrypted: false,
            components: anclav_domain::Components::default(),
            keep_awake: false,
            idle: None,
        },
        projects: vec![],
        ports: vec![],
        failure: None,
        local,
    }
}

fn everyone() -> Vec<(String, Row)> {
    vec![
        ("a".into(), row("a", ProfileState::Stopped)),
        ("b".into(), row("b", ProfileState::Running)),
    ]
}

#[test]
fn a_change_in_one_machine_reads_that_machine_alone() {
    let mut rows = Rows::default();
    let mut read = Vec::new();
    let mut listed = 0;
    let mut list = || {
        listed += 1;
        Some(everyone())
    };
    let first = rows.refresh(&Scope::one("a"), &mut list, |id| {
        read.push(id.to_owned());
        None
    });
    assert!(read.is_empty(), "the first refresh lists every profile");
    assert_eq!(first.profiles.as_ref().map(Vec::len), Some(2));
    assert_eq!(
        first.projects.len(),
        2,
        "the page hears every profile's projects once"
    );
    let news = rows.refresh(&Scope::one("b"), &mut list, |id| {
        read.push(id.to_owned());
        Some(row(id, ProfileState::Stopped))
    });
    assert_eq!(listed, 1, "a change of one profile lists nobody");
    assert_eq!(read, ["b"]);
    let list = news.profiles.unwrap();
    assert_eq!(list[1].state, ProfileState::Stopped);
    assert!(news.projects.is_empty(), "its projects did not change");
}

#[test]
fn nothing_changed_tells_nothing_and_a_gone_profile_leaves_the_list() {
    let mut rows = Rows::default();
    rows.refresh(&Scope::All, || Some(everyone()), |_| None);
    let same = rows.refresh(
        &Scope::one("a"),
        || None,
        |id| Some(row(id, ProfileState::Stopped)),
    );
    assert_eq!(same, News::default());
    let gone = rows.refresh(&Scope::one("a"), || None, |_| None);
    assert_eq!(gone.profiles.unwrap().len(), 1);
    assert_eq!(rows.list()[0].id, "b");
}

#[test]
fn a_list_that_cannot_be_read_keeps_what_the_page_has() {
    let mut rows = Rows::default();
    rows.refresh(&Scope::All, || Some(everyone()), |_| None);
    assert_eq!(rows.refresh(&Scope::All, || None, |_| None), News::default());
    assert_eq!(rows.list().len(), 2);
}

#[test]
fn running_local_ids_and_server_ids_reflect_the_initialized_cache() {
    let mut rows = Rows::default();
    assert_eq!(rows.running_local_ids(), None);
    assert!(rows.server_ids().is_empty());

    rows.refresh(
        &Scope::All,
        || {
            Some(vec![
                (
                    "local-off".into(),
                    row_at("local-off", ProfileState::Stopped, true),
                ),
                (
                    "local-run".into(),
                    row_at("local-run", ProfileState::Running, true),
                ),
                (
                    "local-boot".into(),
                    row_at("local-boot", ProfileState::Starting, true),
                ),
                ("srv-run".into(), row_at("srv-run", ProfileState::Running, false)),
            ])
        },
        |_| None,
    );
    let running: Vec<String> = rows
        .running_local_ids()
        .unwrap()
        .into_iter()
        .map(|id| id.to_string())
        .collect();
    assert_eq!(running, ["local-boot", "local-run"]);
    let servers: Vec<String> = rows.server_ids().into_iter().map(|id| id.to_string()).collect();
    assert_eq!(servers, ["srv-run"]);
}

#[test]
fn detail_snapshot_for_stopped_local_and_remote_tolerates_corrupt_image_and_proxies() {
    use std::fs;
    use std::path::PathBuf;

    use anclav_domain::{Location, ProxyId, PublicExit, ServerId};
    use anclav_store_fs::{Layout, ProgramDirs, Vault};
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let vault = Vault::for_tests(&layout, ProgramDirs::only(Vec::new()));
    let core = Core::new(layout.clone(), vault, PathBuf::new(), PathBuf::new());

    // Point `images/current` to a broken manifest and corrupt `proxies.json`.
    fs::create_dir_all(layout.images().join("broken-img")).unwrap();
    fs::write(layout.images().join("current"), "broken-img").unwrap();
    fs::write(layout.images().join("broken-img/manifest.json"), "{not-json").unwrap();
    fs::write(layout.home().join("proxies.json"), "{not-json").unwrap();

    let mut rng = StdRng::seed_from_u64(19);
    let mut local = views::tests::profile("stopped-local");
    local.exit = PublicExit::Saved {
        id: ProxyId::generate(&mut rng),
    };
    let snap = DetailSnapshot::load(&core, &local).unwrap();
    assert!(!snap.image_older);
    assert_eq!(snap.saved_proxy, None);
    assert_eq!(snap.browser_cap, BrowserCap::NoLayer);

    let mut remote = views::tests::profile("stopped-remote");
    remote.location = Location::Server(ServerId::generate(&mut rng));
    remote.exit = PublicExit::Saved {
        id: ProxyId::generate(&mut rng),
    };
    let stopped = RuntimeStatus::Stopped {
        last: None,
        applied_revision: None,
        error: None,
        idle: false,
    };
    let snap = DetailSnapshot::from_status(&core, &remote, stopped).unwrap();
    assert!(!snap.image_older);
    assert_eq!(snap.saved_proxy, None);
    assert_eq!(snap.browser_cap, BrowserCap::NoLayer);

    // Running remote without booted image tolerates corrupt images/current,
    // while running + saved proxy still propagates corrupt proxies.json.
    let running = RuntimeStatus::Running {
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
        reach: anclav_app::MachineReach::Connected,
        ports: vec![],
        idle: None,
        tool_asks_seq: 0,
        tool_runs_seq: 0,
    };
    assert!(DetailSnapshot::from_status(&core, &remote, running.clone()).is_err());
    remote.exit = PublicExit::System;
    let running_snap = DetailSnapshot::from_status(&core, &remote, running).unwrap();
    assert!(!running_snap.image_older);
    assert_eq!(running_snap.browser_cap, BrowserCap::NoLayer);
}

#[test]
fn row_of_and_rows_refresh_propagate_keep_awake_and_idle_status() {
    use anclav_domain::{IdleReason, IdleState, IdleStatus};

    let mut p = views::tests::profile("idle-row");
    p.keep_awake = true;
    let running = RuntimeStatus::Running {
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
        ports: Vec::new(),
        idle: Some(IdleStatus {
            state: IdleState::Idle,
            last_reason: Some(IdleReason::Ssh),
            stop_at_s: Some(1_800_000_300),
            cpu_percent: Some(3),
        }),
        tool_asks_seq: 0,
        tool_runs_seq: 0,
    };

    let active_row = row_of(&p, Ok(running.clone()), None);
    assert!(active_row.summary.keep_awake);
    assert_eq!(
        active_row.summary.idle,
        Some(views::IdleStatusView {
            state: IdleState::Idle,
            last_reason: Some(IdleReason::Ssh),
            stop_at_s: Some(1_800_000_300),
            cpu_percent: Some(3),
        })
    );
    assert!(
        row_of(&p, Ok(running.clone()), Some(Doing::Stopping))
            .summary
            .idle
            .is_none()
    );

    let mut rows = Rows::default();
    rows.refresh(
        &Scope::All,
        || Some(vec![("idle-row".into(), active_row.clone())]),
        |_| None,
    );
    let mut snoozed = active_row;
    snoozed.summary.idle = Some(views::IdleStatusView {
        state: IdleState::Active,
        last_reason: Some(IdleReason::Snooze),
        stop_at_s: Some(1_800_001_800),
        cpu_percent: Some(3),
    });
    let news = rows.refresh(&Scope::one("idle-row"), || None, |_| Some(snoozed.clone()));
    assert_eq!(news.profiles.unwrap()[0].idle, snoozed.summary.idle);
}

#[test]
fn live_server_ids_leave_out_stopped_and_local_machines() {
    let mut rows = Rows::default();
    assert_eq!(rows.live_server_ids(), None);
    rows.refresh(
        &Scope::All,
        || {
            Some(vec![
                ("srv-off".into(), row_at("srv-off", ProfileState::Stopped, false)),
                ("srv-run".into(), row_at("srv-run", ProfileState::Running, false)),
                (
                    "srv-boot".into(),
                    row_at("srv-boot", ProfileState::Starting, false),
                ),
                (
                    "local-run".into(),
                    row_at("local-run", ProfileState::Running, true),
                ),
            ])
        },
        |_| None,
    );
    let live: Vec<String> = rows
        .live_server_ids()
        .unwrap()
        .into_iter()
        .map(|id| id.to_string())
        .collect();
    assert_eq!(live, ["srv-boot", "srv-run"]);
}

#[test]
fn detail_snapshot_for_running_direct_host_is_never_stale_and_tracks_browser_readiness() {
    use std::path::PathBuf;

    use anclav_app::BrowserStatus;
    use anclav_domain::{BrowserFault, Component, Location, PublicExit, ServerId, ServerMode};
    use anclav_store_fs::{Layout, ProgramDirs, Vault};
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let vault = Vault::for_tests(&layout, ProgramDirs::only(Vec::new()));
    let core = Core::new(layout, vault, PathBuf::new(), PathBuf::new());

    let mut rng = StdRng::seed_from_u64(31);
    let mut direct = views::tests::profile("direct-vps");
    direct.location = Location::Server(ServerId::generate(&mut rng));
    direct.runtime_mode = ServerMode::DirectHost;
    direct.persona_enabled = false;
    direct.exit = PublicExit::System;
    direct.components.set(Component::Browser, true);

    let make_running = |browser| RuntimeStatus::Running {
        phase: anclav_app::MachinePhase::Ready,
        applied_revision: None,
        error: None,
        exit: None,
        identity: None,
        network: None,
        projects: Vec::new(),
        browser,
        install: None,
        outdated: false,
        memory_given_back: 0,
        reach: anclav_app::MachineReach::Connected,
        ports: Vec::new(),
        idle: None,
        tool_asks_seq: 0,
        tool_runs_seq: 0,
    };

    let ready_snap = DetailSnapshot::from_status(
        &core,
        &direct,
        make_running(Some(BrowserStatus::Stopped { closed_unused: None })),
    )
    .unwrap();
    assert!(!ready_snap.changed.any(), "DirectHost must never be stale");
    assert!(!ready_snap.image_older);
    assert_eq!(ready_snap.browser_cap, BrowserCap::Ready);

    let missing_snap = DetailSnapshot::from_status(
        &core,
        &direct,
        make_running(Some(BrowserStatus::Failed {
            error: "Camoufox is not installed on this VPS.".into(),
            why: BrowserFault::NotInstalled,
        })),
    )
    .unwrap();
    assert!(!missing_snap.changed.any());
    assert_eq!(missing_snap.browser_cap, BrowserCap::NoLayer);
}
