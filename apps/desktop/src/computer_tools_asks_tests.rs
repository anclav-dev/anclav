use std::fs;
use std::path::{Path, PathBuf};

use anclav_app::{HostBuildTrustStore, ProjectOptions};
use anclav_domain::{
    AllowedBy, Answer, CustomTool, CustomToolKind, EventKind, FolderGuard, Grant, HostBuildMode, Location,
    MachineEvent, PermissionsState, ServerId, ToolAsk, ToolAskKind, ToolRunRecord, ToolRunResult,
    profile_subject, tool_capability,
};
use anclav_host_build::{Cage, FoundTool, ToolKind, ToolSetId, evaluate_directory};
use anclav_store_fs::{Layout, ProgramDirs, Vault};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::computer_tools::ToolsCache;

fn test_core(dir: &Path) -> Core {
    let layout = Layout::new(dir);
    let vault = Vault::for_tests(&layout, ProgramDirs::only(Vec::new()));
    Core::new(layout, vault, PathBuf::new(), PathBuf::new())
}

fn sample_cargo() -> Vec<FoundTool> {
    vec![FoundTool {
        id: "rust/cargo".into(),
        set: ToolSetId::Rust,
        name: "cargo".into(),
        kind: ToolKind::Program,
        version: Some("1.86.0".into()),
        path: PathBuf::from("/opt/rust/bin/cargo"),
        read_root: PathBuf::from("/opt/rust"),
        custom: false,
    }]
}

fn make_ask(profile_id: &str, id: &str, kind: ToolAskKind, tool_id: &str, tool_name: &str) -> ToolAsk {
    ToolAsk {
        id: id.into(),
        profile_id: profile_id.into(),
        kind,
        tool_id: tool_id.into(),
        tool_name: tool_name.into(),
        version: None,
        project: None,
        args: None,
        changed_scripts: None,
        scripts_digest: None,
        sandboxed: Some(true),
        longest: Some(Grant::Always),
        asked_at: 100,
        waits_for: 120,
    }
}

#[test]
fn t6_01_answering_beta_ask_never_matches_or_mutates_alpha() {
    let dir = tempfile::tempdir().unwrap();
    let core = test_core(dir.path());
    let mut rng = StdRng::seed_from_u64(51);
    let alpha = core.profile_service().create("alpha", &mut rng).unwrap();
    let beta = core.profile_service().create("beta", &mut rng).unwrap();
    let alpha = core
        .profile_service()
        .set_host_build_mode(&alpha.id, HostBuildMode::Restricted)
        .unwrap();
    let beta = core
        .profile_service()
        .set_host_build_mode(&beta.id, HostBuildMode::Restricted)
        .unwrap();

    let alpha_ask = make_ask(
        alpha.id.as_str(),
        "ask-1",
        ToolAskKind::Enable,
        "rust/cargo",
        "cargo",
    );
    let beta_ask = make_ask(
        beta.id.as_str(),
        "ask-1",
        ToolAskKind::Enable,
        "rust/cargo",
        "cargo",
    );

    // Mismatched profile_id on alpha's list is rejected by owner selection.
    assert!(select_ask_for_profile(alpha.id.as_str(), "ask-1", vec![beta_ask.clone()]).is_none());
    let picked = select_ask_for_profile(beta.id.as_str(), "ask-1", vec![alpha_ask, beta_ask]).unwrap();
    assert_eq!(picked.profile_id, beta.id.as_str());

    let cache = ToolsCache::default();
    cache.seed_for_tests(Cage::Seatbelt, sample_cargo(), 1_765_000_000);

    let effective = apply_ask_side_effects(&core, &cache, &beta, &picked, Answer::Always).unwrap();
    assert_eq!(effective, Answer::Always);
    assert!(
        core.permissions
            .get_permission(&profile_subject(beta.id.as_str()), &tool_capability("rust/cargo"))
            .unwrap()
            .enabled
    );
    assert!(
        !core
            .permissions
            .get_permission(
                &profile_subject(alpha.id.as_str()),
                &tool_capability("rust/cargo")
            )
            .unwrap()
            .enabled,
        "alpha must not be mutated when answering beta's ask"
    );
}

#[test]
fn t6_02_drifted_build_script_is_not_approved_on_always() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let fake_home = dir.path().join("home");
    let proj_dir = dir.path().join("proj");
    fs::create_dir_all(&data).unwrap();
    fs::create_dir_all(&fake_home).unwrap();
    fs::create_dir_all(&proj_dir).unwrap();
    fs::write(proj_dir.join("build.rs"), "fn main() { println!(\"v1\"); }\n").unwrap();

    let core = test_core(&data);
    let mut rng = StdRng::seed_from_u64(53);
    let profile = core.profile_service().create("toctou", &mut rng).unwrap();
    let guard = FolderGuard {
        home: fake_home.canonicalize().unwrap(),
        data_dir: data.canonicalize().unwrap(),
        personal: Vec::new(),
        extra_forbidden: Vec::new(),
    };
    core.profile_service()
        .add_project(
            &profile.id,
            proj_dir.canonicalize().unwrap(),
            ProjectOptions {
                name: Some("proj"),
                ignore: vec![],
                allow_private_keys: false,
                keep_git_identity: false,
                guard: &guard,
            },
            &mut rng,
        )
        .unwrap();
    let profile = core
        .profile_service()
        .set_host_build_mode(&profile.id, HostBuildMode::Restricted)
        .unwrap();

    let (snap_v1, _) = evaluate_directory(&proj_dir, None).unwrap();
    let mut ask = make_ask(
        profile.id.as_str(),
        "ask-2",
        ToolAskKind::Run,
        "rust/cargo",
        "cargo",
    );
    ask.project = Some("proj".into());
    ask.changed_scripts = Some(vec!["build.rs".into()]);
    ask.scripts_digest = Some(snap_v1.digest.as_str().to_owned());

    // Mutate build.rs after ask creation, before answering Always (TOCTOU drift).
    fs::write(
        proj_dir.join("build.rs"),
        "fn main() { println!(\"v2-evil\"); }\n",
    )
    .unwrap();

    let cache = ToolsCache::default();
    cache.seed_for_tests(Cage::Seatbelt, sample_cargo(), 1_765_000_000);
    let effective = apply_ask_side_effects(&core, &cache, &profile, &ask, Answer::Always).unwrap();
    assert_eq!(effective, Answer::Always);
    assert!(
        core.host_build_trust.get(&profile.id, "proj").unwrap().is_none(),
        "drifted build.rs must NOT be approved in host_build_trust"
    );

    // When the digest matches the current disk contents, Always DOES approve it.
    let (snap_v2, _) = evaluate_directory(&proj_dir, None).unwrap();
    ask.scripts_digest = Some(snap_v2.digest.as_str().to_owned());
    let _ = apply_ask_side_effects(&core, &cache, &profile, &ask, Answer::Always).unwrap();
    let approved = core.host_build_trust.get(&profile.id, "proj").unwrap().unwrap();
    assert_eq!(approved.digest, snap_v2.digest.as_str());
}

#[test]
fn t6_05_enable_ask_for_missing_tool_downgrades_to_deny() {
    let dir = tempfile::tempdir().unwrap();
    let core = test_core(dir.path());
    let mut rng = StdRng::seed_from_u64(59);
    let profile = core.profile_service().create("missing-tool", &mut rng).unwrap();
    let cache = ToolsCache::default();
    cache.seed_for_tests(Cage::Seatbelt, sample_cargo(), 1_765_000_000);

    let ask = make_ask(
        profile.id.as_str(),
        "ask-missing",
        ToolAskKind::Enable,
        "blender/Blender",
        "Blender",
    );
    let effective = apply_ask_side_effects(&core, &cache, &profile, &ask, Answer::Always).unwrap();
    assert_eq!(effective, Answer::Deny);
    assert!(
        !core
            .permissions
            .get_permission(
                &profile_subject(profile.id.as_str()),
                &tool_capability("blender/Blender")
            )
            .unwrap()
            .enabled
    );
}

#[test]
fn t6_06_tracker_retries_failed_drain_and_clears_session_grants_on_pid_change() {
    let mut tracker = ToolSyncTracker::default();
    let mut attempts = 0u32;

    // First tick with tool_runs_seq=1 fails to drain -> must NOT mark seq 1 as consumed.
    let d1 = tracker.observe_running("p1", Some(100), 0, 1, || {
        attempts += 1;
        false
    });
    assert_eq!(attempts, 1);
    assert!(!d1.asks_changed && !d1.clear_session_grants);

    // Second tick with same tool_runs_seq=1 retries and succeeds.
    let d2 = tracker.observe_running("p1", Some(100), 0, 1, || {
        attempts += 1;
        true
    });
    assert_eq!(attempts, 2);
    assert!(!d2.asks_changed && !d2.clear_session_grants);

    // Third tick with same tool_runs_seq=1 does not re-drain.
    let _ = tracker.observe_running("p1", Some(100), 0, 1, || {
        attempts += 1;
        true
    });
    assert_eq!(attempts, 2);

    // VMM restart between ticks (PID 100 -> 200) clears session grants and re-emits asks.
    let d4 = tracker.observe_running("p1", Some(200), 0, 1, || {
        attempts += 1;
        true
    });
    assert_eq!(attempts, 3);
    assert!(d4.clear_session_grants);
    assert!(d4.asks_changed);

    // Stop clears session grants and re-emits asks once; repeated stop is a no-op.
    let d5 = tracker.observe_stopped("p1");
    assert!(d5.clear_session_grants && d5.asks_changed);
    assert_eq!(tracker.observe_stopped("p1"), SyncDelta::default());
}

#[test]
fn tool_runs_return_newest_first_for_local_and_server_profiles() {
    let dir = tempfile::tempdir().unwrap();
    let core = test_core(dir.path());
    let mut rng = StdRng::seed_from_u64(43);
    let profile = core.profile_service().create("runner", &mut rng).unwrap();

    let first = MachineEvent::tool_ran(ToolRunRecord {
        tool_name: "cargo",
        project: "app",
        args: &["check".into()],
        duration_ms: Some(1200),
        result: ToolRunResult::Succeeded,
        allowed_by: Some(AllowedBy::Once),
    });
    let second = MachineEvent::tool_ran(ToolRunRecord {
        tool_name: "xcodebuild",
        project: "web-shop",
        args: &["build".into()],
        duration_ms: Some(3400),
        result: ToolRunResult::Failed,
        allowed_by: Some(AllowedBy::Always),
    });
    core.events.record(&profile.id, first).unwrap();
    core.events.record(&profile.id, second).unwrap();
    assert_eq!(
        core.events.list(&profile.id, 10).unwrap()[0].kind,
        EventKind::ToolRan
    );

    let runs = tool_runs_in_core(&core, profile.id.as_str()).unwrap();
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].tool_name, "xcodebuild");
    assert_eq!(runs[0].result, ToolRunResult::Failed);
    assert_eq!(runs[1].tool_name, "cargo");
    assert_eq!(runs[1].result, ToolRunResult::Succeeded);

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
    let remote_run = MachineEvent::tool_ran(ToolRunRecord {
        tool_name: "cargo",
        project: "srv-app",
        args: &["test".into()],
        duration_ms: Some(900),
        result: ToolRunResult::Succeeded,
        allowed_by: Some(AllowedBy::Session),
    });
    core.events.record(&remote.id, remote_run).unwrap();
    let remote_runs = tool_runs_in_core(&core, remote.id.as_str()).unwrap();
    assert_eq!(remote_runs.len(), 1);
    assert_eq!(remote_runs[0].tool_name, "cargo");
    assert_eq!(remote_runs[0].project, "srv-app");
}

#[test]
fn unresolvable_enable_asks_are_auto_rejected_while_resolvable_and_run_asks_stay() {
    let dir = tempfile::tempdir().unwrap();
    let core = test_core(dir.path());
    let mut rng = StdRng::seed_from_u64(61);
    let profile = core.profile_service().create("filter", &mut rng).unwrap();
    let pid = profile.id.as_str();
    let mut perms = PermissionsState::default();
    let custom = CustomTool::new(CustomToolKind::Program, "mytool", "/usr/local/bin/mytool").unwrap();
    let custom_id = custom.id.clone();
    perms.add_custom_tool(&profile_subject(pid), custom).unwrap();

    let pair = |id, kind, tid, name| (profile.id.clone(), make_ask(pid, id, kind, tid, name));
    let asks = vec![
        pair("a-missing", ToolAskKind::Enable, "xcode/xcodebuild", "xcodebuild"),
        pair("a-cargo", ToolAskKind::Enable, "rust/cargo", "cargo"),
        pair("a-custom", ToolAskKind::Enable, &custom_id, "mytool"),
        pair("a-run", ToolAskKind::Run, "xcode/xcodebuild", "xcodebuild"),
    ];
    let (kept, rejected) = partition_resolvable_asks(asks, &sample_cargo(), Some(&perms));
    let kept_ids: Vec<&str> = kept.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(kept_ids, vec!["a-cargo", "a-custom", "a-run"]);
    assert_eq!(rejected, vec![(profile.id, "a-missing".to_owned())]);
}

#[test]
fn tracker_reports_only_newly_arrived_asks_and_prunes_closed_ids() {
    let mut tracker = ToolSyncTracker::default();
    let cache = ToolsCache::default();
    let a1 = make_ask("p1", "ask-1", ToolAskKind::Run, "rust/cargo", "cargo");
    let a2 = make_ask("p1", "ask-2", ToolAskKind::Enable, "rust/cargo", "cargo");

    let open1 = vec![a1.clone()];
    let fresh1 = tracker.take_new_asks(&open1);
    assert_eq!(fresh1.len(), 1);
    assert_eq!(fresh1[0].id, "ask-1");
    let ids1 = BTreeSet::from(["ask-1"]);
    assert_eq!(cache.claim_unalerted_asks(&ids1, &fresh1).len(), 1);
    assert!(cache.claim_unalerted_asks(&ids1, &fresh1).is_empty());

    let open2 = vec![a1, a2];
    let fresh2 = tracker.take_new_asks(&open2);
    assert_eq!(fresh2.len(), 1);
    assert_eq!(fresh2[0].id, "ask-2");
    let ids2 = BTreeSet::from(["ask-1", "ask-2"]);
    assert_eq!(cache.claim_unalerted_asks(&ids2, &fresh2).len(), 1);

    assert!(tracker.take_new_asks(&[]).is_empty());
    cache.prune_alerted_asks(&[]);
    assert!(tracker.seen_ask_ids.is_empty());
}
