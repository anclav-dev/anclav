//! Tests for post-boot change detection, project syncing, and unsynced delete guards.

use super::*;

#[test]
fn a_running_machine_with_an_old_exit_or_presets_is_reported() {
    let w = World::new();
    let profiles = w.profiles();
    let p = profiles.create("Work", &mut StdRng::seed_from_u64(6)).unwrap();
    w.svc().start(&p.id).unwrap();
    profiles.set_exit(&p.id, &anclav_domain::Exit::System).unwrap();
    let changed = |w: &World| match w.svc().start(&p.id).unwrap() {
        StartOutcome::AlreadyRunning { changed } => Some(changed),
        StartOutcome::Started { .. } => None,
    };
    let exit = SinceBoot {
        exit: true,
        ..SinceBoot::default()
    };
    assert_eq!(changed(&w), Some(exit));
    // The command line says so as the app does: the same rule.
    let off = anclav_domain::PresetChange::Set {
        preset: anclav_domain::Harness::ClaudeCode,
        on: false,
    };
    profiles.change_presets(&p.id, &[off]).unwrap();
    assert_eq!(
        changed(&w),
        Some(SinceBoot {
            presets: true,
            ..exit
        })
    );
    let status = w.svc().status(&p.id).unwrap();
    let now = w.store.load(&p.id).unwrap().unwrap();
    assert!(w.svc().since_boot(&now, &status).unwrap().any());
    let old_device = RuntimeStatus::Running {
        phase: MachinePhase::Ready,
        applied_revision: Some(now.device_revision - 1),
        error: None,
        exit: Some(now.exit.clone()),
        identity: None,
        network: None,
        projects: vec![],
        browser: None,
        install: None,
        outdated: false,
        memory_given_back: 0,
        reach: crate::MachineReach::Local,
        ports: vec![],
        idle: None,
        tool_asks_seq: 0,
        tool_runs_seq: 0,
    };
    let mut booted = w.store.state(&p.id).unwrap();
    booted.presets = Some(now.presets.clone());
    let device = SinceBoot::of(&now, &old_device, &booted);
    assert!(device.device && !device.exit && !device.presets && !device.resources);
}

#[test]
fn projects_go_with_every_boot_and_reach_a_running_machine() {
    let w = World::new();
    let profiles = w.profiles();
    let mut rng = StdRng::seed_from_u64(7);
    let p = profiles.create("Work", &mut rng).unwrap();
    profiles
        .add_project(&p.id, "/Users/me/web app".into(), options(None, vec![]), &mut rng)
        .unwrap();
    w.svc().start(&p.id).unwrap();
    let plan = w.runtime.plans().pop().unwrap();
    let user = p.device.user.as_str();
    assert_eq!(plan.projects[0].guest_path, format!("/home/{user}/work/web-app"));
    profiles
        .add_project(
            &p.id,
            "/Users/me/api".into(),
            options(Some("api"), vec!["*.tmp".into()]),
            &mut rng,
        )
        .unwrap();
    // A new user applies on the next start: the running machine keeps its home.
    let mut renamed = p.device.clone();
    renamed.user = "someone".try_into().unwrap();
    profiles.update_device(&p.id, renamed, &FakeHost).unwrap();
    assert!(w.svc().update_projects(&p.id).unwrap(), "applied live");
    let api = w.runtime.projects.borrow().last().unwrap().guest_path.clone();
    assert_eq!(api, format!("/home/{user}/work/api"));
    let projects = match w.svc().status(&p.id).unwrap() {
        RuntimeStatus::Running { projects, .. } => projects,
        RuntimeStatus::Stopped { .. } => vec![],
    };
    let names: Vec<&str> = projects.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["web-app", "api"]);
    profiles.remove_project(&p.id, "web-app").unwrap();
    assert!(profiles.remove_project(&p.id, "web-app").is_err());
}

static GUARD: std::sync::LazyLock<anclav_domain::FolderGuard> =
    std::sync::LazyLock::new(|| anclav_domain::FolderGuard {
        home: "/Users/me".into(),
        data_dir: "/Users/me/Library/Application Support/Anclav".into(),
        personal: Vec::new(),
        extra_forbidden: Vec::new(),
    });

fn options(name: Option<&str>, ignore: Vec<String>) -> crate::profiles::ProjectOptions<'_> {
    crate::profiles::ProjectOptions {
        name,
        ignore,
        allow_private_keys: false,
        keep_git_identity: false,
        guard: &GUARD,
    }
}

#[test]
fn a_folder_belongs_to_one_profile() {
    let w = World::new();
    let profiles = w.profiles();
    let mut rng = StdRng::seed_from_u64(10);
    let a = profiles.create("A", &mut rng).unwrap();
    let b = profiles.create("B", &mut rng).unwrap();
    profiles
        .add_project(&a.id, "/Users/me/app".into(), options(None, vec![]), &mut rng)
        .unwrap();
    for folder in ["/Users/me/app", "/Users/me/app/sub", "/Users/me"] {
        let err = profiles
            .add_project(&b.id, folder.into(), options(Some("x"), vec![]), &mut rng)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("profile a") || err.contains("home folder"),
            "{folder}: {err}"
        );
    }
}

#[test]
fn the_home_folder_is_never_a_project() {
    let w = World::new();
    let profiles = w.profiles();
    let mut rng = StdRng::seed_from_u64(8);
    let p = profiles.create("Work", &mut rng).unwrap();
    let err = profiles
        .add_project(&p.id, "/Users/me".into(), options(None, vec![]), &mut rng)
        .unwrap_err()
        .to_string();
    assert!(err.contains("home folder"), "{err}");
}

#[test]
fn a_machine_whose_last_sync_did_not_finish_is_not_deleted_without_force() {
    let w = World::new();
    let profiles = w.profiles();
    let p = profiles.create("Work", &mut StdRng::seed_from_u64(9)).unwrap();
    *w.runtime.unsynced.borrow_mut() = vec!["app".into()];
    let err = profiles
        .delete(&p.id, &w.runtime, &w.disks, &FakeKeys, false)
        .unwrap_err()
        .to_string();
    assert!(err.contains("did not finish"), "{err}");
    profiles
        .delete(&p.id, &w.runtime, &w.disks, &FakeKeys, true)
        .unwrap();
}
