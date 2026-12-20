use super::*;
use anclav_domain::SyncLimits;
use anclav_vmm_protocol::IdlePolicy;

fn make_named_spec(name: &str, host_path: PathBuf) -> ProjectSpec {
    ProjectSpec {
        name: name.into(),
        host_path,
        guest_path: format!("/home/dev/work/{name}"),
        ignore: vec![],
        binding: format!("b-{name}"),
        allow_private_keys: false,
        keep_git_identity: false,
        limits: SyncLimits::default(),
    }
}

fn make_spec(host_path: PathBuf) -> ProjectSpec {
    make_named_spec("app", host_path)
}

#[test]
fn start_refuses_symlink_or_non_directory_host_path() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("real");
    std::fs::create_dir_all(&target).unwrap();
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let file = dir.path().join("file");
    std::fs::write(&file, "x").unwrap();

    let board = Arc::new(StatusBoard::new(dir.path().join("status.json")));
    let idle = Arc::new(Idle::new(IdlePolicy::default()));
    let projects = Projects::new(
        dir.path().to_owned(),
        dir.path().to_owned(),
        vec!["/Users/me".into()],
        board,
        idle,
    );

    let err_link = projects.start(make_spec(link)).unwrap_err();
    assert_eq!(err_link.fault, Fault::SyncFailed);
    assert!(err_link.detail.contains("real directory"), "{err_link:?}");

    let err_file = projects.start(make_spec(file)).unwrap_err();
    assert_eq!(err_file.fault, Fault::SyncFailed);
}

#[test]
fn set_before_set_initial_prevents_boot_specs_from_overwriting_live_update() {
    let dir = tempfile::tempdir().unwrap();
    let boot_dir = dir.path().join("boot-proj");
    let live_dir = dir.path().join("live-proj");
    std::fs::create_dir_all(&boot_dir).unwrap();
    std::fs::create_dir_all(&live_dir).unwrap();

    let board = Arc::new(StatusBoard::new(dir.path().join("status.json")));
    let idle = Arc::new(Idle::new(IdlePolicy::default()));
    let projects = Projects::new(
        dir.path().to_owned(),
        dir.path().to_owned(),
        vec!["/Users/me".into()],
        Arc::clone(&board),
        Arc::clone(&idle),
    );

    let boot_spec = make_named_spec("boot", boot_dir.clone());
    let live_spec = make_named_spec("live", live_dir.clone());

    // Live ControlRequest::Projects update arrives before start_when_ready finishes waiting.
    projects.set(vec![live_spec.clone()]);
    projects.set_initial(vec![boot_spec.clone()]);

    let running_names: Vec<String> = projects.running.lock().unwrap().keys().cloned().collect();
    assert_eq!(running_names, vec!["live"]);
    assert_eq!(projects.running.lock().unwrap()["live"].spec, live_spec);
    let board_names: Vec<String> = board.get().projects.into_iter().map(|p| p.name).collect();
    assert_eq!(board_names, vec!["live"]);

    projects.finish(Duration::from_secs(1));

    // Also verify an empty live update (removing all projects) is not resurrected by set_initial.
    let board2 = Arc::new(StatusBoard::new(dir.path().join("status2.json")));
    let projects2 = Projects::new(
        dir.path().to_owned(),
        dir.path().to_owned(),
        vec!["/Users/me".into()],
        Arc::clone(&board2),
        Arc::clone(&idle),
    );
    projects2.set(vec![]);
    projects2.set_initial(vec![boot_spec.clone()]);
    assert!(projects2.running.lock().unwrap().is_empty());
    assert!(board2.get().projects.is_empty());

    // Normal boot order: set_initial applies boot specs when set() has not run yet.
    let board3 = Arc::new(StatusBoard::new(dir.path().join("status3.json")));
    let projects3 = Projects::new(
        dir.path().to_owned(),
        dir.path().to_owned(),
        vec!["/Users/me".into()],
        Arc::clone(&board3),
        idle,
    );
    projects3.set_initial(vec![boot_spec]);
    let running3: Vec<String> = projects3.running.lock().unwrap().keys().cloned().collect();
    assert_eq!(running3, vec!["boot"]);
    projects3.set(vec![live_spec]);
    let running3_after: Vec<String> = projects3.running.lock().unwrap().keys().cloned().collect();
    assert_eq!(running3_after, vec!["live"]);
    projects3.finish(Duration::from_secs(1));
}
