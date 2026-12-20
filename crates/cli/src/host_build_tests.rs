use std::fs;
use std::os::unix::fs::PermissionsExt;

use anclav_app::ProjectOptions;
use anclav_domain::{EventKind, FolderGuard};
use clap::Parser;
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;

#[derive(Parser)]
struct TestCli {
    #[command(subcommand)]
    cmd: HostBuildCmd,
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
    let (profile, project, program, args) = match parsed.cmd {
        HostBuildCmd::Run {
            profile,
            project,
            program,
            args,
        } => Some((profile, project, program, args)),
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
    assert_eq!(program, "cargo");
    assert_eq!(args, vec!["build", "--release"]);

    let digest = "a".repeat(64);
    let parsed = TestCli::try_parse_from(["host-build", "approve", "mac-dev", "app", &digest]).unwrap();
    assert!(matches!(parsed.cmd, HostBuildCmd::Approve { .. }));

    let parsed = TestCli::try_parse_from(["host-build", "revoke", "mac-dev", "app"]).unwrap();
    assert!(matches!(parsed.cmd, HostBuildCmd::Revoke { .. }));

    let parsed = TestCli::try_parse_from(["host-build", "enable", "mac-dev"]).unwrap();
    assert!(matches!(parsed.cmd, HostBuildCmd::Enable { profile, restart: false } if profile == "mac-dev"));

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
            HostBuildCmd::Mode { profile, mode, restart: false } if profile == "mac-dev" && mode == expected
        ));
    }
    let parsed = TestCli::try_parse_from(["host-build", "mode", "mac-dev", "full", "--restart"]).unwrap();
    assert!(matches!(parsed.cmd, HostBuildCmd::Mode { restart: true, .. }));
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
        personal: Vec::new(),
        extra_forbidden: Vec::new(),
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
        HostBuildProgram::try_from("cargo").unwrap(),
        vec!["check".into()],
    )
    .unwrap_err();
    assert!(err.to_string().contains("host build bridge is off"), "{err}");

    // Switching mode via CLI helper records HostBuildChanged audit event.
    set_mode(&ctx, profile.id.as_str(), HostBuildMode::Full, false).unwrap();
    let events = ctx.events.list(&profile.id, 10).unwrap();
    assert_eq!(events[0].kind, EventKind::HostBuildChanged);
    assert_eq!(events[0].fact_of("mode"), Some("full"));

    // CLI approve fails closed when provided digest does not match disk.
    let wrong = "b".repeat(64);
    assert!(verify_and_collect_scripts(&ctx, &profile.id, "demo", &wrong).is_err());
    let (snap, _) = evaluate_directory(&project, None).unwrap();
    assert!(verify_and_collect_scripts(&ctx, &profile.id, "demo", snap.digest.as_str()).is_ok());

    // LocalFullMacAdapter runs a developer tool directly in the project without approval.
    let mut full_cfg =
        LocalFullMacConfig::new(fake_home.canonicalize().unwrap(), "alice".into(), "my-mac".into());
    full_cfg.tool_search_path = format!("{}:{DEFAULT_TOOL_SEARCH_PATH}", bin_dir.display());
    full_cfg.tool_dirs = vec![bin_dir.clone()];
    let adapter = LocalFullMacAdapter {
        inner: LocalFullMac::new(full_cfg),
    };
    let svc = HostBuildService::new(&ctx.profiles, &ctx.host_build_trust, &adapter);
    let outcome = svc
        .run(
            &profile.id,
            "demo",
            HostBuildProgram::try_from("open").unwrap(),
            vec!["build/App.app".into()],
        )
        .unwrap();
    assert!(matches!(
        outcome,
        HostBuildOutcome::Completed { exit_code: 0, ref redacted_stdout, .. }
            if redacted_stdout.contains("OPEN_FULL_OK")
    ));
}
