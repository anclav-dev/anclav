use std::path::Path;
use std::time::Duration;

use anclav_domain::{ProfileId, ProxyId};
use clap::Parser;
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::{Cli, Cmd};

#[test]
fn cli_parses_run_with_flags_and_trailing_command() {
    let basic = Cli::try_parse_from(["anclav", "run", "."]).unwrap();
    assert!(matches!(
        basic.cmd,
        Cmd::Run(a) if a.dir == Path::new(".")
            && a.ttl.is_none()
            && a.exit.is_none()
            && !a.keep
            && a.command.is_empty()
    ));

    let full = Cli::try_parse_from([
        "anclav",
        "run",
        "./untrusted-repo",
        "--ttl",
        "2h",
        "--exit",
        "tor",
        "--keep",
        "--",
        "cargo",
        "test",
        "--all",
    ])
    .unwrap();
    assert!(matches!(
        full.cmd,
        Cmd::Run(a) if a.dir == Path::new("./untrusted-repo")
            && a.ttl.as_deref() == Some("2h")
            && a.exit.as_deref() == Some("tor")
            && a.keep
            && a.command == vec!["cargo", "test", "--all"]
    ));

    let saved = Cli::try_parse_from(["anclav", "run", "/tmp/repo", "--exit", "saved:0123456789ab"]).unwrap();
    assert!(matches!(
        saved.cmd,
        Cmd::Run(a) if a.exit.as_deref() == Some("saved:0123456789ab")
    ));
}

#[cfg(debug_assertions)]
#[test]
fn cli_parses_debug_console_subcommand_in_debug_builds() {
    let parsed = Cli::try_parse_from(["anclav", "console", "disp-deadbeef"]).unwrap();
    assert!(matches!(parsed.cmd, Cmd::Console { id } if id == "disp-deadbeef"));
}

#[test]
fn parse_run_exit_accepts_offline_system_tor_and_saved() {
    assert_eq!(parse_run_exit(None).unwrap(), RunExit::None);
    assert_eq!(parse_run_exit(Some("none")).unwrap(), RunExit::None);
    assert_eq!(parse_run_exit(Some("system")).unwrap(), RunExit::System);
    assert_eq!(parse_run_exit(Some("direct")).unwrap(), RunExit::System);
    assert_eq!(parse_run_exit(Some("tor")).unwrap(), RunExit::Tor);

    let pid = ProxyId::try_from("0123456789ab").unwrap();
    assert_eq!(
        parse_run_exit(Some("saved:0123456789ab")).unwrap(),
        RunExit::Saved(pid)
    );

    assert!(parse_run_exit(Some("saved:not-a-valid-id")).is_err());
    assert!(parse_run_exit(Some("http://1.2.3.4:8080")).is_err());
    assert!(parse_run_exit(Some("bogus")).is_err());
}

#[test]
fn ready_status_and_remote_script_format_cleanly() {
    let id = ProfileId::try_from("disp-deadbeef").unwrap();
    assert_eq!(
        ready_status_line(&id, &RunExit::None, None, false),
        "anclav: disposable vm disp-deadbeef ready (offline, auto-delete on exit)"
    );
    assert_eq!(
        ready_status_line(&id, &RunExit::System, Some(Duration::from_secs(7200)), true),
        "anclav: disposable vm disp-deadbeef ready (exit system, ttl 2h, --keep)"
    );

    let shell = build_remote_script("/home/dev/work/my repo", &[]).unwrap();
    assert!(shell.contains("cd -- '/home/dev/work/my repo'"), "{shell}");
    assert!(shell.contains("exec \"${SHELL:-/bin/bash}\" -l"), "{shell}");

    let cmd = build_remote_script(
        "/home/dev/work/repo",
        &["cargo".into(), "test".into(), "--nocapture".into()],
    )
    .unwrap();
    assert!(
        cmd.contains("cd -- /home/dev/work/repo && exec -- cargo test --nocapture"),
        "{cmd}"
    );
}

#[test]
fn build_remote_script_safely_quotes_metacharacters_and_leading_dashes() {
    let script = build_remote_script(
        "/home/dev/work/-leading-dash",
        &[
            "-c".into(),
            "foo; rm -rf /".into(),
            "$(id)".into(),
            "$HOME".into(),
            "a'b".into(),
        ],
    )
    .unwrap();
    assert!(
        script.contains(
            "cd -- /home/dev/work/-leading-dash && exec -- -c 'foo; rm -rf /' '$(id)' '$HOME' 'a'\\''b'"
        ),
        "{script}"
    );
    assert!(build_remote_script("/home/dev/work", &["a\0b".into()]).is_err());
}

#[test]
fn run_refuses_system_and_anclav_data_directories_before_creating_profile() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());

    for forbidden in [Path::new("/"), Path::new("/etc"), ctx.layout.home()] {
        let err = run(
            &ctx,
            &RunArgs {
                dir: forbidden.to_path_buf(),
                ttl: None,
                exit: None,
                keep: false,
                command: Vec::new(),
            },
        )
        .unwrap_err();
        assert!(
            !err.to_string().is_empty(),
            "expected refusal for {}",
            forbidden.display()
        );
    }
    assert!(
        ctx.profile_service().list().unwrap().is_empty(),
        "no ephemeral profile may be created for refused directories"
    );
}

#[test]
fn ephemeral_guard_deletes_by_default_and_preserves_with_keep_never_touching_host_dir() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let repo = dir.path().join("untrusted-repo");
    std::fs::create_dir_all(&repo).unwrap();
    let sentinel = repo.join("README.md");
    std::fs::write(&sentinel, "do not delete").unwrap();

    let ctx = Ctx::for_tests(&data);
    let mut rng = StdRng::seed_from_u64(55);
    let svc = ctx.profile_service();

    // 1. Without --keep: dropping EphemeralGuard deletes the profile completely, preserving host dir.
    let (p_del, _del_lease) = svc.create_ephemeral(Some(1_900_000_000), &mut rng).unwrap();
    let del_id = p_del.id.clone();
    {
        let _guard = EphemeralGuard::new(&ctx, del_id.clone());
    }
    assert!(
        svc.get(&del_id).is_err(),
        "ephemeral profile must be deleted on drop"
    );
    assert_eq!(std::fs::read_to_string(&sentinel).unwrap(), "do not delete");

    // 2. With --keep armed: dropping EphemeralGuard keeps the profile and clears ephemeral flags.
    let (p_keep, _keep_lease) = svc.create_ephemeral(Some(1_700_000_000), &mut rng).unwrap();
    let keep_id = p_keep.id.clone();
    {
        let mut guard = EphemeralGuard::new(&ctx, keep_id.clone());
        guard.arm_keep(true);
    }
    let kept = svc.get(&keep_id).unwrap();
    assert!(!kept.ephemeral, "--keep must clear ephemeral flag");
    assert_eq!(kept.ephemeral_expires_at, None);
    assert_eq!(std::fs::read_to_string(&sentinel).unwrap(), "do not delete");

    // Subsequent expired-ephemeral housekeeping must NOT delete the kept profile.
    let report = ctx.prune_expired_ephemeral().unwrap();
    assert!(report.pruned.is_empty());
    assert!(svc.get(&keep_id).is_ok());
}

#[test]
fn run_rejects_invalid_ttl_before_creating_profile() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let repo = dir.path().join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let ctx = Ctx::for_tests(&data);

    let err = run(
        &ctx,
        &RunArgs {
            dir: repo,
            ttl: Some("30s".into()),
            exit: None,
            keep: false,
            command: Vec::new(),
        },
    )
    .unwrap_err();
    assert!(err.to_string().contains("at least 1m"), "{err}");
    assert!(ctx.profile_service().list().unwrap().is_empty());
}

#[test]
fn command_waits_for_the_first_complete_sync_even_when_the_directory_exists() {
    let dir = tempfile::tempdir().unwrap();
    let test = dir.path().join("test_build.py");
    let script = build_remote_script(
        dir.path().to_str().unwrap(),
        &["test".into(), "-f".into(), "test_build.py".into()],
    )
    .unwrap();
    let mut reports = [
        None,
        Some(SyncReport {
            pending: 1,
            ..SyncReport::default()
        }),
        Some(SyncReport {
            files: 1,
            ..SyncReport::default()
        }),
    ]
    .into_iter();
    let report = || -> Result<Option<SyncReport>> {
        let next = reports.next().unwrap();
        if next.as_ref().is_some_and(|s| s.files == 1) {
            std::fs::write(&test, "test suite")?;
        }
        Ok(next)
    };
    assert!(
        wait_for_sync(INITIAL_SYNC_TIMEOUT, report, || None)
            .unwrap()
            .is_none()
    );
    assert!(
        std::process::Command::new("bash")
            .args(["-c", &script])
            .status()
            .unwrap()
            .success()
    );
}

#[test]
fn sync_wait_accepts_an_empty_project_and_retries_a_broken_connection() {
    let mut reports = [
        SyncReport {
            fault: Some(Fault::SyncBroke),
            ..SyncReport::default()
        },
        SyncReport::default(),
    ]
    .into_iter();
    let result = wait_for_sync(
        INITIAL_SYNC_TIMEOUT,
        || Ok(Some(reports.next().unwrap())),
        || None,
    );
    assert!(result.unwrap().is_none());
    assert!(reports.next().is_none());
}

#[test]
fn sync_failure_or_timeout_never_counts_as_ready() {
    let failed = SyncReport {
        error: Some("no disk space".to_owned()),
        ..SyncReport::default()
    };
    let err = wait_for_sync(INITIAL_SYNC_TIMEOUT, || Ok(Some(failed.clone())), || None).unwrap_err();
    assert!(err.to_string().contains("no disk space"));
    let err = wait_for_sync(Duration::ZERO, || Ok(None), || None).unwrap_err();
    assert!(err.to_string().contains("timed out"));
    let timeout = Duration::from_millis(10);
    let ready_at_deadline = wait_for_sync(
        timeout,
        || {
            std::thread::sleep(timeout);
            Ok(Some(SyncReport::default()))
        },
        || None,
    );
    assert!(
        ready_at_deadline.unwrap().is_none(),
        "a final report succeeding at the deadline must not be discarded as a timeout"
    );
    let pending_at_deadline = wait_for_sync(
        timeout,
        || {
            std::thread::sleep(timeout);
            Ok(Some(SyncReport {
                pending: 2,
                ..SyncReport::default()
            }))
        },
        || None,
    );
    let msg = pending_at_deadline.unwrap_err().to_string();
    assert!(msg.contains("timed out") && msg.contains("2 pending changes"), "{msg}");
}

#[test]
fn ttl_expiring_during_the_status_request_wins_over_readiness() {
    let expired = std::cell::Cell::new(false);
    let status = || {
        std::thread::sleep(Duration::from_millis(20));
        expired.set(true);
        Ok(Some(SyncReport::default()))
    };
    let code = wait_for_sync(INITIAL_SYNC_TIMEOUT, status, || {
        expired.get().then_some(ExitCode::from(124))
    })
    .unwrap();
    assert_eq!(code, Some(ExitCode::from(124)));
}

#[test]
fn cancellation_takes_priority_over_the_sync_deadline() {
    let code = wait_for_sync(Duration::ZERO, || unreachable!(), || Some(ExitCode::from(130))).unwrap();
    assert_eq!(code, Some(ExitCode::from(130)));
}

#[test]
fn read_errors_block_commands_until_the_project_is_complete() {
    let mut sync = SyncReport {
        files: 1,
        not_synced: 1,
        ..SyncReport::default()
    };
    let check = |s: &SyncReport| wait_for_sync(INITIAL_SYNC_TIMEOUT, || Ok(Some(s.clone())), || None);
    assert!(check(&sync).unwrap_err().to_string().contains("could not read 1"));
    sync.not_synced = 0;
    assert!(check(&sync).unwrap().is_none());
}

#[test]
fn timeout_reports_the_last_pending_count() {
    let status = || {
        Ok(Some(SyncReport {
            pending: 7,
            ..SyncReport::default()
        }))
    };
    let error = wait_for_sync(Duration::from_millis(50), status, || None).unwrap_err();
    assert!(error.to_string().contains("7 pending changes"));
}
