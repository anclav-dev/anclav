use std::fs;
use std::path::PathBuf;

use anclav_app::ProjectOptions;
use anclav_domain::{FolderGuard, Location, ServerId};
use anclav_store_fs::{HOST_BUILD_TRUST_FILE, Layout, ProgramDirs, Vault};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::error::Code;

fn test_core(dir: &std::path::Path) -> Core {
    let layout = Layout::new(dir);
    let vault = Vault::for_tests(&layout, ProgramDirs::only(Vec::new()));
    Core::new(layout, vault, PathBuf::new(), PathBuf::new())
}

fn attach_project(
    core: &Core,
    id: &anclav_domain::ProfileId,
    name: &str,
    folder: PathBuf,
    fake_home: &std::path::Path,
    data_dir: &std::path::Path,
) {
    let guard = FolderGuard {
        home: fake_home.canonicalize().unwrap(),
        data_dir: data_dir.canonicalize().unwrap(),
        personal: Vec::new(),
        extra_forbidden: Vec::new(),
    };
    let mut rng = StdRng::seed_from_u64(19);
    core.profile_service()
        .add_project(
            id,
            folder.canonicalize().unwrap(),
            ProjectOptions {
                name: Some(name),
                ignore: vec![],
                allow_private_keys: false,
                keep_git_identity: false,
                guard: &guard,
            },
            &mut rng,
        )
        .unwrap();
}

#[test]
fn status_approve_toctou_and_revoke_lifecycle() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let fake_home = dir.path().join("home");
    let plain = dir.path().join("plain");
    let scripted = dir.path().join("scripted");
    let gone = dir.path().join("gone");
    fs::create_dir_all(&data).unwrap();
    fs::create_dir_all(&fake_home).unwrap();
    fs::create_dir_all(&plain).unwrap();
    fs::create_dir_all(&scripted).unwrap();
    fs::create_dir_all(&gone).unwrap();
    fs::write(plain.join("main.rs"), "fn main() {}\n").unwrap();
    fs::write(scripted.join("build.rs"), "fn main() {}\n").unwrap();

    let core = test_core(&data);
    let mut rng = StdRng::seed_from_u64(11);
    let profile = core.profile_service().create("builder", &mut rng).unwrap();
    attach_project(&core, &profile.id, "plain", plain, &fake_home, &data);
    attach_project(
        &core,
        &profile.id,
        "scripted",
        scripted.clone(),
        &fake_home,
        &data,
    );
    attach_project(&core, &profile.id, "gone", gone.clone(), &fake_home, &data);
    fs::remove_dir_all(&gone).unwrap();

    core.profile_service()
        .set_host_build_enabled(&profile.id, true)
        .unwrap();

    let status = status_in_core(&core, profile.id.as_str()).unwrap();
    assert!(status.enabled);
    assert_eq!(status.mode, HostBuildMode::Restricted);
    assert_eq!(status.projects.len(), 3);
    assert!(status.last_build.is_none());

    let plain_view = status.projects.iter().find(|p| p.name == "plain").unwrap();
    assert_eq!(plain_view.state, HostBuildProjectState::None);
    assert!(plain_view.digest.is_none());

    let gone_view = status.projects.iter().find(|p| p.name == "gone").unwrap();
    assert_eq!(gone_view.state, HostBuildProjectState::Unreadable);

    let scripted_view = status.projects.iter().find(|p| p.name == "scripted").unwrap();
    assert_eq!(scripted_view.state, HostBuildProjectState::NeedsApproval);
    assert_eq!(scripted_view.changed_scripts, vec!["build.rs"]);
    let digest = scripted_view.digest.clone().unwrap();

    // TOCTOU protection: stale digest must be refused with why=changed without saving trust.
    let stale_digest = "0".repeat(64);
    let err = approve_in_core(&core, profile.id.as_str(), "scripted", &stale_digest).unwrap_err();
    assert_eq!(err.code, Code::HostBuildTrustDigest);
    assert_eq!(err.params.get("why").map(String::as_str), Some("changed"));
    assert!(
        core.host_build_trust
            .get(&profile.id, "scripted")
            .unwrap()
            .is_none()
    );

    // Malformed digest is rejected without why=changed.
    let malformed = approve_in_core(&core, profile.id.as_str(), "scripted", "not-a-digest").unwrap_err();
    assert_eq!(malformed.code, Code::HostBuildTrustDigest);
    assert!(!malformed.params.contains_key("why"));

    // Unattached project is rejected with ProjectNotFound.
    let missing_proj = approve_in_core(&core, profile.id.as_str(), "unknown", &stale_digest).unwrap_err();
    assert_eq!(missing_proj.code, Code::ProjectNotFound);

    // Unreadable project directory returns typed HostBuildScan with path-free params.
    let unreadable = approve_in_core(&core, profile.id.as_str(), "gone", &stale_digest).unwrap_err();
    assert_eq!(unreadable.code, Code::HostBuildScan);
    assert_eq!(
        unreadable.params.get("why").map(String::as_str),
        Some("unreadable")
    );
    assert!(!unreadable.params.contains_key("detail"));
    assert!(
        !unreadable
            .to_string()
            .contains(&dir.path().to_string_lossy().to_string())
    );

    // Matching digest approves and transitions to Approved.
    let approved = approve_in_core(&core, profile.id.as_str(), "scripted", &digest).unwrap();
    let approved_view = approved.projects.iter().find(|p| p.name == "scripted").unwrap();
    assert_eq!(approved_view.state, HostBuildProjectState::Approved);
    assert_eq!(approved_view.digest.as_deref(), Some(digest.as_str()));
    assert!(approved_view.approved_at.is_some());
    assert!(approved_view.changed_scripts.is_empty());

    // Revoking clears approval and returns to NeedsApproval.
    let revoked = revoke_in_core(&core, profile.id.as_str(), "scripted").unwrap();
    let revoked_view = revoked.projects.iter().find(|p| p.name == "scripted").unwrap();
    assert_eq!(revoked_view.state, HostBuildProjectState::NeedsApproval);
    assert_eq!(revoked_view.changed_scripts, vec!["build.rs"]);
}

#[test]
fn server_profiles_are_supported_and_plan_requires_opt_in() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    fs::create_dir_all(&data).unwrap();
    let core = test_core(&data);
    let mut rng = StdRng::seed_from_u64(13);

    let local = core.profile_service().create("local", &mut rng).unwrap();
    assert!(plan_for_profile(&core.layout, &local).unwrap().is_none());

    let enabled = core
        .profile_service()
        .set_host_build_enabled(&local.id, true)
        .unwrap();
    let plan = plan_for_profile(&core.layout, &enabled).unwrap().unwrap();
    assert!(plan.enabled);
    assert_eq!(plan.mode, HostBuildMode::Restricted);
    assert_eq!(plan.profile_id, enabled.id.as_str());
    assert_eq!(
        plan.trust_store_path,
        core.layout.home().join(HOST_BUILD_TRUST_FILE)
    );
    assert_eq!(plan.permissions_path, core.layout.home().join(PERMISSIONS_FILE));

    let full = core
        .profile_service()
        .set_host_build_mode(&local.id, HostBuildMode::Full)
        .unwrap();
    let full_plan = plan_for_profile(&core.layout, &full).unwrap().unwrap();
    assert!(full_plan.enabled);
    assert_eq!(full_plan.mode, HostBuildMode::Full);
    let full_status = status_in_core(&core, full.id.as_str()).unwrap();
    assert!(full_status.enabled);
    assert_eq!(full_status.mode, HostBuildMode::Full);
    assert!(
        full_status.projects.is_empty(),
        "Full mode asks for no approval: no project scan"
    );

    // Changing mode via `set_mode_in_core` reports change and builds an audit `MachineEvent`.
    let (back_off, set) = set_mode_in_core(&core, full.id.as_str(), HostBuildMode::Off, false).unwrap();
    assert!(set.changed && !set.restart, "a stopped machine needs no restart");
    assert_eq!(set.prev, Some(HostBuildMode::Full));
    // Agreed to restart, a stopped machine is still not started by a mode change.
    let (_, agreed) = set_mode_in_core(&core, full.id.as_str(), HostBuildMode::Full, true).unwrap();
    assert!(agreed.changed && !agreed.restart);
    set_mode_in_core(&core, full.id.as_str(), HostBuildMode::Off, false).unwrap();
    let (still_off, set_again) =
        set_mode_in_core(&core, full.id.as_str(), HostBuildMode::Off, false).unwrap();
    assert!(!set_again.changed);
    assert_eq!(still_off.host_build_mode, HostBuildMode::Off);
    let event = crate::events::host_build_changed_event(&core, &back_off);
    assert_eq!(event.kind, anclav_domain::EventKind::HostBuildChanged);
    assert_eq!(event.fact_of("mode"), Some("off"));
    core.events.record(&full.id, event).unwrap();
    let recorded = core.events.list(&full.id, 10).unwrap();
    assert_eq!(recorded[0].kind, anclav_domain::EventKind::HostBuildChanged);
    assert_eq!(recorded[0].fact_of("mode"), Some("off"));

    let server_id = ServerId::generate(&mut rng);
    let device = core.profile_service().draw(&mut rng);
    let remote = core
        .profile_service()
        .create_with(
            "remote",
            device,
            core.profile_service().new_resources(),
            Location::Server(server_id),
        )
        .unwrap();
    assert!(plan_for_profile(&core.layout, &remote).unwrap().is_none());
    let off_status = status_in_core(&core, remote.id.as_str()).unwrap();
    assert!(!off_status.enabled && off_status.mode == HostBuildMode::Off);
    assert_eq!(last_in_core(&core, remote.id.as_str()).unwrap(), None);

    let remote_restricted = core
        .profile_service()
        .set_host_build_mode(&remote.id, HostBuildMode::Restricted)
        .unwrap();
    let remote_plan = plan_for_profile(&core.layout, &remote_restricted)
        .unwrap()
        .unwrap();
    assert!(remote_plan.enabled);
    assert_eq!(remote_plan.mode, HostBuildMode::Restricted);
    assert_eq!(remote_plan.profile_id, remote.id.as_str());

    let remote_full = core
        .profile_service()
        .set_host_build_mode(&remote.id, HostBuildMode::Full)
        .unwrap();
    let remote_full_plan = plan_for_profile(&core.layout, &remote_full).unwrap().unwrap();
    assert_eq!(remote_full_plan.mode, HostBuildMode::Full);

    // Server profile last build record is read from `RemoteMachines::state_dir`.
    let remote_state = core.runtime.server().state_dir(&remote.id);
    fs::create_dir_all(&remote_state).unwrap();
    let remote_rec = HostBuildLast {
        project: "svc".into(),
        finished_at: 1_765_000_123,
        result: HostBuildResult::Succeeded,
    };
    anclav_vmm_protocol::host_build::write_last_build(&remote_state, &remote_rec).unwrap();
    assert_eq!(
        last_in_core(&core, remote.id.as_str()).unwrap(),
        Some(HostBuildLastView::from(remote_rec))
    );
}

#[test]
fn host_build_scan_errors_map_to_typed_reasons_without_host_paths() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let fake_home = dir.path().join("home");
    let outside = dir.path().join("outside.txt");
    let linked = dir.path().join("linked");
    fs::create_dir_all(&data).unwrap();
    fs::create_dir_all(&fake_home).unwrap();
    fs::create_dir_all(&linked).unwrap();
    fs::write(&outside, "secret\n").unwrap();
    std::os::unix::fs::symlink(&outside, linked.join("escape.rs")).unwrap();

    let core = test_core(&data);
    let mut rng = StdRng::seed_from_u64(23);
    let profile = core.profile_service().create("scanner", &mut rng).unwrap();
    attach_project(&core, &profile.id, "linked", linked, &fake_home, &data);

    let err = approve_in_core(&core, profile.id.as_str(), "linked", &"0".repeat(64)).unwrap_err();
    assert_eq!(err.code, Code::HostBuildScan);
    assert_eq!(err.params.get("why").map(String::as_str), Some("symlink"));
    assert!(
        !err.to_string()
            .contains(&dir.path().to_string_lossy().to_string())
    );

    assert_eq!(
        scan_error_why(&HostBuildError::SymlinkEscape {
            link: "/secret/host/link".into(),
            target: "/etc/passwd".into(),
        }),
        "symlink"
    );
    assert_eq!(
        scan_error_why(&HostBuildError::HardlinkRejected {
            path: "/secret/host/file".into(),
            nlink: 2,
        }),
        "hardlink"
    );
    assert_eq!(
        scan_error_why(&HostBuildError::SpecialFileRejected {
            path: "/secret/host/sock".into(),
        }),
        "specialFile"
    );
    assert_eq!(
        scan_error_why(&HostBuildError::InvalidPath {
            path: "/secret/host/bad".into(),
            reason: "bad",
        }),
        "invalidPath"
    );
    assert_eq!(
        scan_error_why(&HostBuildError::Io {
            context: "read",
            source: std::io::Error::other("io"),
        }),
        "unreadable"
    );
}

#[test]
fn last_build_is_read_from_the_run_directory_for_status_and_the_light_poll() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    fs::create_dir_all(&data).unwrap();
    let core = test_core(&data);
    let mut rng = StdRng::seed_from_u64(29);
    let profile = core.profile_service().create("poller", &mut rng).unwrap();
    core.profile_service()
        .set_host_build_mode(&profile.id, HostBuildMode::Full)
        .unwrap();

    assert_eq!(last_in_core(&core, profile.id.as_str()).unwrap(), None);
    assert_eq!(
        status_in_core(&core, profile.id.as_str()).unwrap().last_build,
        None
    );

    let run_dir = core.layout.run(&profile.id);
    fs::create_dir_all(&run_dir).unwrap();
    let record = HostBuildLast {
        project: "app".into(),
        finished_at: 1_765_000_000,
        result: HostBuildResult::NeedsApproval,
    };
    anclav_vmm_protocol::host_build::write_last_build(&run_dir, &record).unwrap();

    let expected = HostBuildLastView {
        project: "app".into(),
        finished_at: 1_765_000_000,
        result: HostBuildResult::NeedsApproval,
    };
    assert_eq!(
        last_in_core(&core, profile.id.as_str()).unwrap(),
        Some(expected.clone())
    );
    let status = status_in_core(&core, profile.id.as_str()).unwrap();
    assert_eq!(status.last_build, Some(expected));

    let json = serde_json::to_value(&status).unwrap();
    assert_eq!(
        json["lastBuild"],
        serde_json::json!({ "project": "app", "finishedAt": 1_765_000_000, "result": "needsApproval" })
    );

    // A broken record reads as no build rather than an error.
    fs::write(
        run_dir.join(anclav_vmm_protocol::host_build::HOST_BUILD_LAST_FILE),
        "{",
    )
    .unwrap();
    assert_eq!(last_in_core(&core, profile.id.as_str()).unwrap(), None);
}

#[test]
fn a_machine_that_cannot_take_the_mode_is_restarted_and_other_failures_stay_errors() {
    let id = anclav_domain::ProfileId::try_from("p1").unwrap();
    assert!(!restart_to_apply(Ok(())).unwrap());
    assert!(restart_to_apply(Err(AppError::MachineOutdated(id.clone()))).unwrap());
    assert!(matches!(
        restart_to_apply(Err(AppError::OnServer(id))),
        Err(AppError::OnServer(_))
    ));
}

#[test]
fn a_stricter_mode_is_one_that_lets_a_build_do_less() {
    assert!(HostBuildMode::Off.is_stricter_than(HostBuildMode::Restricted));
    assert!(HostBuildMode::Restricted.is_stricter_than(HostBuildMode::Full));
    assert!(!HostBuildMode::Full.is_stricter_than(HostBuildMode::Restricted));
    assert!(!HostBuildMode::Off.is_stricter_than(HostBuildMode::Off));
}
