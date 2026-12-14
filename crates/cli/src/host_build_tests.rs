use std::fs;
use std::os::unix::fs::PermissionsExt;

use anclav_app::ProjectOptions;
use anclav_domain::FolderGuard;
use clap::Parser;
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;

#[cfg(target_os = "macos")]
use {
    anclav_app::{HostBuildTrustStore, ProfileService},
    anclav_domain::ProfileId,
    anclav_runtime_krun::HostLimits,
    anclav_store_fs::{FileVault, FsHostBuildTrustStore, FsProfiles},
    std::path::{Path, PathBuf},
};

#[derive(Parser)]
struct TestCli {
    #[command(subcommand)]
    cmd: HostBuildCmd,
}

#[cfg(target_os = "macos")]
struct SandboxFixture {
    _dir: tempfile::TempDir,
    project: PathBuf,
    profile_id: ProfileId,
    profiles: FsProfiles,
    trust: FsHostBuildTrustStore,
    adapter: LocalSandboxedMacAdapter,
}

#[cfg(target_os = "macos")]
fn setup_sandbox_fixture() -> SandboxFixture {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let scratch = dir.path().join("scratch");
    let fake_home = dir.path().join("home");
    let bin_dir = dir.path().join("bin");
    let project = dir.path().join("demo");
    fs::create_dir_all(&fake_home).unwrap();
    fs::create_dir_all(&bin_dir).unwrap();
    fs::create_dir_all(project.join("src")).unwrap();

    // Deterministic stub `cargo` script so the test runs offline without toolchain caches.
    let stub_cargo = bin_dir.join("cargo");
    fs::write(
        &stub_cargo,
        "#!/bin/sh\nprintf 'cwd=%s home=%s user=alice host=my-mac\\n' \"$(pwd)\" \"$HOME\"\n",
    )
    .unwrap();
    fs::set_permissions(&stub_cargo, Permissions::from_mode(0o755)).unwrap();

    fs::write(
        project.join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    fs::write(project.join("build.rs"), "fn main() {}\n").unwrap();
    fs::write(project.join("src/main.rs"), "fn main() {}\n").unwrap();

    let layout = Layout::new(&data);
    let profiles = FsProfiles::new(layout.clone());
    let trust = FsHostBuildTrustStore::new(layout);
    let host = HostLimits::new(&data);
    let vault = FileVault::new(data.join("vault"));
    let psvc = ProfileService::new(&profiles, &host, &vault);
    let mut rng = StdRng::seed_from_u64(42);
    let profile = psvc.create("mac-dev", &mut rng).unwrap();
    let canonical_home = fake_home.canonicalize().unwrap();
    let canonical_data = data.canonicalize().unwrap();
    let canonical_bin = bin_dir.canonicalize().unwrap();
    let canonical_project = project.canonicalize().unwrap();
    let guard = FolderGuard {
        home: canonical_home.clone(),
        data_dir: canonical_data.clone(),
    };
    psvc.add_project(
        &profile.id,
        canonical_project,
        ProjectOptions {
            name: Some("demo"),
            ignore: vec![],
            allow_private_keys: false,
            keep_git_identity: false,
            guard: &guard,
        },
        &mut rng,
    )
    .unwrap();

    let mut cfg = LocalSandboxedMacConfig::new(scratch, canonical_home, "alice".into(), "my-mac".into());
    cfg.anclav_home = Some(canonical_data);
    cfg.extra_readonly_roots = vec![canonical_bin.clone()];
    cfg.tool_search_path = format!("{}:{DEFAULT_TOOL_SEARCH_PATH}", canonical_bin.display());
    let adapter = LocalSandboxedMacAdapter {
        inner: LocalSandboxedMac::new(cfg),
    };

    SandboxFixture {
        _dir: dir,
        project,
        profile_id: profile.id,
        profiles,
        trust,
        adapter,
    }
}

#[cfg(target_os = "macos")]
fn expect_needs_approval(outcome: HostBuildOutcome) -> (Vec<String>, String) {
    match outcome {
        HostBuildOutcome::NeedsApproval {
            changed_scripts,
            digest,
        } => Some((changed_scripts, digest)),
        HostBuildOutcome::Completed { .. } => None,
    }
    .unwrap()
}

#[test]
fn parses_run_approve_and_revoke_subcommands() {
    let parsed = TestCli::try_parse_from([
        "host-build",
        "run",
        "mac-dev",
        "app",
        "cargo",
        "--",
        "build",
        "--release",
    ])
    .unwrap();
    let (profile, project, tool, args) = match parsed.cmd {
        HostBuildCmd::Run {
            profile,
            project,
            tool,
            args,
        } => Some((profile, project, tool, args)),
        HostBuildCmd::Approve { .. }
        | HostBuildCmd::Revoke { .. }
        | HostBuildCmd::Mode { .. }
        | HostBuildCmd::Enable { .. }
        | HostBuildCmd::Disable { .. }
        | HostBuildCmd::Status { .. } => None,
    }
    .unwrap();
    assert_eq!(profile, "mac-dev");
    assert_eq!(project, "app");
    assert_eq!(tool, "cargo");
    assert_eq!(args, vec!["build", "--release"]);

    let digest = "a".repeat(64);
    let parsed = TestCli::try_parse_from(["host-build", "approve", "mac-dev", "app", &digest]).unwrap();
    assert!(matches!(parsed.cmd, HostBuildCmd::Approve { .. }));

    let parsed = TestCli::try_parse_from(["host-build", "revoke", "mac-dev", "app"]).unwrap();
    assert!(matches!(parsed.cmd, HostBuildCmd::Revoke { .. }));

    let parsed = TestCli::try_parse_from(["host-build", "enable", "mac-dev"]).unwrap();
    assert!(matches!(parsed.cmd, HostBuildCmd::Enable { profile } if profile == "mac-dev"));

    let parsed = TestCli::try_parse_from(["host-build", "disable", "mac-dev"]).unwrap();
    assert!(matches!(parsed.cmd, HostBuildCmd::Disable { profile } if profile == "mac-dev"));

    let parsed = TestCli::try_parse_from(["host-build", "status", "mac-dev"]).unwrap();
    assert!(matches!(parsed.cmd, HostBuildCmd::Status { profile } if profile == "mac-dev"));

    for (arg, expected) in [
        ("off", HostBuildMode::Off),
        ("restricted", HostBuildMode::Restricted),
        ("full", HostBuildMode::Full),
    ] {
        let parsed = TestCli::try_parse_from(["host-build", "mode", "mac-dev", arg]).unwrap();
        assert!(matches!(
            parsed.cmd,
            HostBuildCmd::Mode { profile, mode } if profile == "mac-dev" && mode == expected
        ));
    }
    assert!(TestCli::try_parse_from(["host-build", "mode", "mac-dev", "bogus"]).is_err());
}

#[test]
fn project_status_line_reports_none_needs_approval_approved_and_unreadable() {
    let dir = tempfile::tempdir().unwrap();
    let plain = dir.path().join("plain");
    fs::create_dir_all(&plain).unwrap();
    fs::write(plain.join("main.rs"), "fn main() {}\n").unwrap();
    assert_eq!(project_status_line(&plain, None), "no scripts");

    let scripted = dir.path().join("scripted");
    fs::create_dir_all(&scripted).unwrap();
    fs::write(scripted.join("build.rs"), "fn main() {}\n").unwrap();
    let (snap, _) = evaluate_directory(&scripted, None).unwrap();
    let short = &snap.digest.as_str()[..SHORT_DIGEST_LEN];
    assert_eq!(
        project_status_line(&scripted, None),
        format!("needs approval ({short}, 1 script)")
    );
    let approval = HostBuildApproval {
        digest: snap.digest.as_str().to_owned(),
        approved_at: 100,
        scripts: snap.scripts,
    };
    assert_eq!(
        project_status_line(&scripted, Some(&approval)),
        format!("approved ({short})")
    );
    assert_eq!(
        project_status_line(&dir.path().join("missing"), None),
        "unreadable"
    );
}

#[test]
fn scratch_root_enforces_private_mode_and_rejects_symlinks() {
    let dir = tempfile::tempdir().unwrap();
    let scratch = dir.path().join("fresh-scratch");
    ensure_private_scratch_root(&scratch).unwrap();
    let mode = fs::metadata(&scratch).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);

    // Pre-existing directory with broader permissions is tightened back to 0o700.
    fs::set_permissions(&scratch, Permissions::from_mode(0o755)).unwrap();
    ensure_private_scratch_root(&scratch).unwrap();
    let tightened = fs::metadata(&scratch).unwrap().permissions().mode() & 0o777;
    assert_eq!(tightened, 0o700);

    // Symlink scratch root must be rejected even when pointing to a valid directory.
    let target = dir.path().join("real-target");
    fs::create_dir_all(&target).unwrap();
    let link = dir.path().join("link-scratch");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    assert!(ensure_private_scratch_root(&link).is_err());

    // Regular file at scratch root path must be rejected.
    let file = dir.path().join("file-scratch");
    fs::write(&file, "not a dir").unwrap();
    assert!(ensure_private_scratch_root(&file).is_err());
}

#[cfg(target_os = "macos")]
#[test]
fn local_adapter_enforces_script_gated_and_runs_sandboxed_after_approval() {
    let fx = setup_sandbox_fixture();
    let svc = HostBuildService::new(&fx.profiles, &fx.trust, &fx.adapter);

    // First run pauses with NeedsApproval.
    let first = svc
        .run(&fx.profile_id, "demo", HostBuildTool::Cargo, vec!["check".into()])
        .unwrap();
    let (scripts, digest) = expect_needs_approval(first);
    assert!(scripts.contains(&"Cargo.toml".to_owned()));
    assert!(scripts.contains(&"build.rs".to_owned()));
    assert_eq!(digest.len(), 64);

    // Approving persists the digest + per-script hashes and unlocks click-free rebuilds.
    let (snapshot, _) = evaluate_directory(&fx.project, None).unwrap();
    assert_eq!(snapshot.digest.as_str(), digest);
    svc.approve(&fx.profile_id, "demo", &digest, snapshot.scripts)
        .unwrap();
    assert_eq!(
        fx.trust.get(&fx.profile_id, "demo").unwrap().map(|a| a.digest),
        Some(digest.clone())
    );

    if Path::new("/usr/bin/sandbox-exec").is_file() {
        // Regular source edit keeps the digest identical and auto-allows.
        fs::write(
            fx.project.join("src/main.rs"),
            "fn main() { println!(\"v2\"); }\n",
        )
        .unwrap();
        let completed = svc
            .run(&fx.profile_id, "demo", HostBuildTool::Cargo, vec!["check".into()])
            .unwrap();
        let (exit_code, timed_out, redacted_stdout) = match completed {
            HostBuildOutcome::Completed {
                exit_code,
                timed_out,
                redacted_stdout,
                ..
            } => Some((exit_code, timed_out, redacted_stdout)),
            HostBuildOutcome::NeedsApproval { .. } => None,
        }
        .unwrap();
        assert_eq!(exit_code, 0);
        assert!(!timed_out);
        assert!(redacted_stdout.contains("cwd=/work/demo"), "{redacted_stdout}");
        assert!(redacted_stdout.contains("home=/home/user"), "{redacted_stdout}");
        assert!(!redacted_stdout.contains("alice"), "{redacted_stdout}");
        assert!(!redacted_stdout.contains("my-mac"), "{redacted_stdout}");
    }

    // Modifying build.rs invalidates the approved digest and reports ONLY build.rs.
    fs::write(
        fx.project.join("build.rs"),
        "fn main() { println!(\"changed\"); }\n",
    )
    .unwrap();
    let after_script_edit = svc
        .run(&fx.profile_id, "demo", HostBuildTool::Cargo, vec!["check".into()])
        .unwrap();
    let (changed_scripts, new_digest) = expect_needs_approval(after_script_edit);
    assert_ne!(new_digest, digest);
    assert!(changed_scripts.contains(&"build.rs".to_owned()));
    assert!(
        !changed_scripts.contains(&"Cargo.toml".to_owned()),
        "unchanged Cargo.toml must not be flagged: {changed_scripts:?}"
    );

    assert!(svc.revoke(&fx.profile_id, "demo").unwrap());
    assert!(fx.trust.get(&fx.profile_id, "demo").unwrap().is_none());
}

#[test]
fn cli_run_selects_runner_by_mode_and_refuses_off() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(&dir.path().join("data"));
    let mut rng = StdRng::seed_from_u64(51);
    let profile = ctx.profile_service().create("cli-modes", &mut rng).unwrap();
    let fake_home = dir.path().join("home");
    let project = dir.path().join("demo");
    let bin_dir = dir.path().join("bin");
    fs::create_dir_all(&fake_home).unwrap();
    fs::create_dir_all(project.join("build/App.app")).unwrap();
    fs::create_dir_all(&bin_dir).unwrap();
    let stub_open = bin_dir.join("open");
    fs::write(&stub_open, "#!/bin/sh\necho OPEN_FULL_OK\n").unwrap();
    fs::set_permissions(&stub_open, Permissions::from_mode(0o755)).unwrap();

    let guard = FolderGuard {
        home: fake_home.canonicalize().unwrap(),
        data_dir: dir.path().join("data").canonicalize().unwrap(),
    };
    ctx.profile_service()
        .add_project(
            &profile.id,
            project.canonicalize().unwrap(),
            ProjectOptions {
                name: Some("demo"),
                ignore: vec![],
                allow_private_keys: false,
                keep_git_identity: false,
                guard: &guard,
            },
            &mut rng,
        )
        .unwrap();

    // Off mode refuses `host-build run`.
    let err = run_for_profile_mode(
        &ctx,
        &profile.id,
        "demo",
        HostBuildTool::Cargo,
        vec!["check".into()],
    )
    .unwrap_err();
    assert!(err.to_string().contains("host build bridge is off"), "{err}");

    // Switching mode via CLI helper records HostBuildChanged audit event.
    set_mode(&ctx, profile.id.as_str(), HostBuildMode::Full).unwrap();
    let events = ctx.events.list(&profile.id, 10).unwrap();
    assert_eq!(events[0].kind, EventKind::HostBuildChanged);
    assert_eq!(events[0].fact_of("mode"), Some("full"));

    // CLI approve fails closed when provided digest does not match disk.
    let wrong = "b".repeat(64);
    assert!(verify_and_collect_scripts(&ctx, &profile.id, "demo", &wrong).is_err());
    let (snap, _) = evaluate_directory(&project, None).unwrap();
    assert!(verify_and_collect_scripts(&ctx, &profile.id, "demo", snap.digest.as_str()).is_ok());

    // LocalFullMacAdapter executes `open` directly on an app inside the project without approval.
    let mut full_cfg =
        LocalFullMacConfig::new(fake_home.canonicalize().unwrap(), "alice".into(), "my-mac".into());
    full_cfg.tool_search_path = format!("{}:{DEFAULT_TOOL_SEARCH_PATH}", bin_dir.display());
    let adapter = LocalFullMacAdapter {
        inner: LocalFullMac::new(full_cfg),
    };
    let svc = HostBuildService::new(&ctx.profiles, &ctx.host_build_trust, &adapter);
    let outcome = svc
        .run(
            &profile.id,
            "demo",
            HostBuildTool::Open,
            vec!["build/App.app".into()],
        )
        .unwrap();
    assert!(matches!(
        outcome,
        HostBuildOutcome::Completed { exit_code: 0, ref redacted_stdout, .. }
            if redacted_stdout.contains("OPEN_FULL_OK")
    ));
}
