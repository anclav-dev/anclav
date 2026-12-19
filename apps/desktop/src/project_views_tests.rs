use std::fs;

use anclav_app::{MachinePhase, MachineReach};
use anclav_domain::{Device, Fault, ProfileId, ProjectName, PublicExit, REPORT_PATHS};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;

fn profile() -> Profile {
    let app = Project::new(
        ProjectName::try_from("app".to_owned()).unwrap(),
        "/Users/me/code/app".into(),
        vec!["*.log".into()],
        "b1".into(),
    )
    .unwrap();
    Profile {
        id: ProfileId::try_from("work").unwrap(),
        name: "Work".into(),
        device: Device::generate(&mut StdRng::seed_from_u64(1), ""),
        resources: anclav_domain::Resources::default(),
        device_revision: 1,
        exit: PublicExit::None,
        entry: anclav_domain::EntryOverride::Inherit,
        exit_pin: anclav_domain::ExitPin::Off,
        projects: vec![app],
        presets: anclav_domain::Presets::default(),
        browser: None,
        components: anclav_domain::Components::default(),
        vault_id: None,
        harnesses: std::collections::BTreeMap::new(),
        providers: std::collections::BTreeSet::new(),
        signs_in: std::collections::BTreeSet::new(),
        accounts: std::collections::BTreeMap::new(),
        forget_other_accounts: false,
        endpoints: Vec::new(),
        claude_code_endpoint: None,
        endpoint_keys: std::collections::BTreeSet::new(),
        variables: std::collections::BTreeSet::new(),
        location: anclav_domain::Location::Local,
        runtime_mode: anclav_domain::ServerMode::MicroVm,
        encrypted: false,
        journal: anclav_domain::JournalSettings::default(),
        folder: None,
        icon: None,
        color: None,
        host_build_mode: anclav_domain::HostBuildMode::Off,
        persona_enabled: false,
        agents_enabled: true,
        vault_enabled: false,
        pinned_ports: vec![],
        ephemeral: false,
        ephemeral_expires_at: None,
        notes: None,
        tags: vec![],
        keep_awake: false,
    }
}

fn machine(phase: MachinePhase, error: Option<Failure>, report: Option<SyncReport>) -> RuntimeStatus {
    RuntimeStatus::Running {
        phase,
        applied_revision: Some(1),
        error,
        exit: None,
        identity: None,
        network: None,
        projects: vec![ProjectSync {
            name: "app".into(),
            state: String::new(),
            report,
        }],
        browser: None,
        install: None,
        outdated: false,
        memory_given_back: 0,
        reach: MachineReach::Local,
        ports: vec![],
        idle: None,
        tool_asks_seq: 0,
        tool_runs_seq: 0,
    }
}

fn running(report: Option<SyncReport>) -> RuntimeStatus {
    machine(MachinePhase::Ready, None, report)
}

fn view(status: &RuntimeStatus) -> ProjectView {
    let p = profile();
    projects(&p, status).remove(0)
}

#[test]
fn the_state_follows_the_machine_and_the_sync_report() {
    let stopped = RuntimeStatus::Stopped {
        last: None,
        applied_revision: None,
        error: None,
        idle: false,
    };
    assert_eq!(view(&stopped).state, SyncState::Off);
    assert_eq!(view(&running(None)).state, SyncState::Starting);
    let synced = SyncReport {
        files: 1234,
        ..SyncReport::default()
    };
    let v = view(&running(Some(synced)));
    assert_eq!((v.state, v.files), (SyncState::Synced, 1234));
    let busy = SyncReport {
        pending: 12,
        ..SyncReport::default()
    };
    assert_eq!(view(&running(Some(busy))).state, SyncState::Syncing);
    let broken = SyncReport {
        pending: 3,
        error: Some("cannot reach the guest: refused".into()),
        fault: Some(Fault::SyncUnreachable),
        ..SyncReport::default()
    };
    let v = view(&running(Some(broken)));
    assert_eq!(v.state, SyncState::Error);
    let error = v.error.unwrap();
    assert_eq!(error.code, Code::SyncUnreachable);
    assert_eq!(error.params["detail"], "cannot reach the guest: refused");
    let older = SyncReport {
        error: Some("words only".into()),
        ..SyncReport::default()
    };
    assert_eq!(view(&running(Some(older))).error.unwrap().code, Code::SyncFailed);
}

#[test]
fn the_rows_follow_the_machines_phase_not_only_the_last_report() {
    let old = Some(SyncReport {
        files: 10,
        ..SyncReport::default()
    });
    let crashed = Failure::new(Fault::AgentSilent, "agent crashed");
    let failed = view(&machine(MachinePhase::Failed, Some(crashed), old.clone()));
    assert_eq!(failed.state, SyncState::Error);
    assert_eq!(failed.error.map(|e| e.code), Some(Code::AgentSilent));
    let stopped_failed = RuntimeStatus::Stopped {
        last: Some(MachinePhase::Failed),
        applied_revision: None,
        error: Some(Failure::new(Fault::Unknown, "bad locale")),
        idle: false,
    };
    let error = view(&stopped_failed).error.unwrap();
    assert_eq!(
        (error.code, error.params["detail"].as_str()),
        (Code::MachineFailed, "bad locale")
    );
    let stopping = view(&machine(MachinePhase::Stopping, None, old.clone()));
    assert_eq!((stopping.state, stopping.files), (SyncState::Off, 0));
    for phase in [MachinePhase::Booting, MachinePhase::Applied] {
        assert_eq!(
            view(&machine(phase, None, old.clone())).state,
            SyncState::Starting
        );
    }
}

#[test]
fn a_project_added_while_the_machine_runs_is_starting_until_its_first_cycle() {
    let mut status = running(None);
    if let RuntimeStatus::Running { projects, .. } = &mut status {
        projects.clear();
    }
    assert_eq!(view(&status).state, SyncState::Starting);
}

#[test]
fn a_view_lists_the_first_reported_files_and_counts_them_all() {
    let many: Vec<String> = (0..REPORT_PATHS * 3).map(|i| format!("f{i}.conflict")).collect();
    // A VMM from before the counts sends every path: the view cuts them too.
    let report = SyncReport {
        conflicts: many.clone(),
        held_back: vec!["notes.md".into()],
        ..SyncReport::default()
    };
    let v = view(&running(Some(report)));
    assert_eq!(v.conflicts, many[..REPORT_PATHS]);
    assert_eq!(v.conflict_count, REPORT_PATHS * 3);
    assert_eq!((v.held_back.len(), v.held_back_count), (1, 1));
}

#[test]
fn a_view_serializes_with_the_names_the_page_reads() {
    let report = SyncReport {
        conflicts: vec!["a.txt.conflict-guest-20261208-153012".into()],
        held_back: vec!["notes.md".into()],
        ..SyncReport::default()
    };
    let p = profile();
    let json = serde_json::to_value(view(&running(Some(report)))).unwrap();
    assert_eq!(json["name"], "app");
    assert_eq!(json["hostPath"], "/Users/me/code/app");
    assert_eq!(
        json["guestPath"],
        format!("/home/{}/work/app", p.device.user.as_str())
    );
    assert_eq!(json["state"], "synced");
    assert_eq!(json["ignore"][0], "*.log");
    assert_eq!(json["heldBack"][0], "notes.md");
    assert_eq!(json["conflictCount"], 1);
    assert_eq!(json["heldBackCount"], 1);
    assert_eq!(json["notSynced"], 0);
    assert!(json.get("error").is_none(), "{json}");
}

#[test]
fn finder_shows_the_folder_or_a_reported_file_inside_it_and_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("app");
    fs::create_dir_all(folder.join("src")).unwrap();
    let copy = "src/a.rs.conflict-host-20261208-153012";
    fs::write(folder.join(copy), "x").unwrap();
    fs::write(dir.path().join("secret"), "x").unwrap();
    // A reported name that leads out of the folder through a link.
    std::os::unix::fs::symlink(dir.path().join("secret"), folder.join("out")).unwrap();
    let real = folder.canonicalize().unwrap();
    let reported = vec![copy.to_owned(), "out".to_owned(), "../secret".to_owned()];
    assert_eq!(reveal_target(&folder, &reported, None).unwrap(), real);
    assert_eq!(
        reveal_target(&folder, &reported, Some(copy)).unwrap(),
        real.join(copy)
    );
    for other in ["src/a.rs", "../secret", "/etc/hosts", "out"] {
        assert_eq!(
            reveal_target(&folder, &reported, Some(other)).unwrap_err().code,
            Code::Internal,
            "{other}"
        );
    }
    assert!(reveal_target(&dir.path().join("gone"), &reported, None).is_err());
    assert!(find(&profile(), "nope").is_err());
}

#[cfg(target_os = "macos")]
#[test]
fn finder_only_ever_reveals_never_opens() {
    // A folder named like an app would launch with a plain `open`.
    let cmd = reveal_command(Path::new("/Users/me/code/Tool.app"));
    assert_eq!(cmd.get_program(), "/usr/bin/open");
    let args: Vec<_> = cmd.get_args().collect();
    assert_eq!(args, ["-R", "/Users/me/code/Tool.app"]);
}

#[cfg(not(target_os = "macos"))]
#[test]
fn the_file_manager_is_shown_the_holding_folder_never_the_file() {
    let cmd = reveal_command(Path::new("/home/me/code/run.sh"));
    assert_eq!(cmd.get_program(), "xdg-open");
    let args: Vec<_> = cmd.get_args().collect();
    assert_eq!(args, ["/home/me/code"]);
    let root: Vec<_> = reveal_command(Path::new("/"))
        .get_args()
        .map(ToOwned::to_owned)
        .collect();
    assert_eq!(root, ["/"]);
}

#[test]
fn a_running_machine_keeps_the_home_it_booted_with() {
    let p = profile();
    let mut status = running(None);
    if let RuntimeStatus::Running { identity, .. } = &mut status {
        let mut booted = p.device.identity();
        booted.user = "before".try_into().unwrap();
        *identity = Some(booted);
    }
    assert_eq!(projects(&p, &status)[0].guest_path, "/home/before/work/app");
}
