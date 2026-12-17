use super::*;
use anclav_domain::SyncLimits;
use anclav_vmm_protocol::IdlePolicy;

fn make_spec(host_path: PathBuf) -> ProjectSpec {
    ProjectSpec {
        name: "app".into(),
        host_path,
        guest_path: "/home/dev/work/app".into(),
        ignore: vec![],
        binding: "b1".into(),
        allow_private_keys: false,
        keep_git_identity: false,
        limits: SyncLimits::default(),
    }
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
