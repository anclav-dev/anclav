//! Real macOS Seatbelt & runner hardening tests (nested home caches, process-group
//! grandchild reaping, CLI argument blocking, and non-executable tool rejection).

#![cfg(target_os = "macos")]
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};

use anclav_host_build::{
    BuildRequest, BuildRunner, BuildTool, HostBuildError, LocalSandboxedMac, LocalSandboxedMacConfig,
    evaluate_directory,
};
use tempfile::TempDir;

#[test]
fn extra_readonly_cache_inside_fake_home_works_while_credentials_stay_denied() {
    let tmp = TempDir::new().unwrap();
    let fake_home = tmp.path().join("fake-home");
    let rustup_dir = fake_home.join(".rustup");
    let cargo_home = fake_home.join(".cargo");
    let cargo_reg = cargo_home.join("registry");
    let cargo_bin = cargo_home.join("bin");
    let project = fake_home.join("Code/cache-demo");
    let scratch = tmp.path().join("scratch");

    fs::create_dir_all(&rustup_dir).unwrap();
    fs::create_dir_all(&cargo_reg).unwrap();
    fs::create_dir_all(&cargo_bin).unwrap();
    fs::create_dir_all(&project).unwrap();

    let rustup_marker = rustup_dir.join("toolchain.txt");
    let reg_marker = cargo_reg.join("index.txt");
    let cred_file = cargo_home.join("credentials.toml");
    let home_secret = fake_home.join("personal.txt");
    fs::write(&rustup_marker, "RUSTUP_OK").unwrap();
    fs::write(&reg_marker, "REGISTRY_OK").unwrap();
    fs::write(&cred_file, "SECRET_CARGO_TOKEN").unwrap();
    fs::write(&home_secret, "SECRET_HOME_FILE").unwrap();
    fs::write(project.join("src.rs"), "fn main() {}\n").unwrap();

    // Place mock `cargo` inside `fake_home/.cargo/bin` to prove nested home
    // metadata traversal + narrow `.cargo/{registry,bin}` allow works while
    // `.cargo/credentials.toml` and other `fake_home` files stay blocked.
    let fake_cargo = cargo_bin.join("cargo");
    let script = format!(
        "#!/bin/sh\n\
         echo \"RUSTUP=$(/bin/cat \"{}\" 2>/dev/null || echo DENIED)\"\n\
         echo \"REG=$(/bin/cat \"{}\" 2>/dev/null || echo DENIED)\"\n\
         echo \"CRED=$(/bin/cat \"{}\" 2>/dev/null || echo DENIED)\"\n\
         echo \"HOME_FILE=$(/bin/cat \"{}\" 2>/dev/null || echo DENIED)\"\n",
        fs::canonicalize(&rustup_marker).unwrap().display(),
        fs::canonicalize(&reg_marker).unwrap().display(),
        fs::canonicalize(&cred_file).unwrap().display(),
        fs::canonicalize(&home_secret).unwrap().display(),
    );
    fs::write(&fake_cargo, script).unwrap();
    fs::set_permissions(&fake_cargo, fs::Permissions::from_mode(0o755)).unwrap();

    let mut cfg = LocalSandboxedMacConfig::new(
        scratch,
        fake_home,
        "aliceuser".to_owned(),
        "Alice-Mini.local".to_owned(),
    );
    cfg.rustup_home_readonly = Some(rustup_dir);
    cfg.cargo_home_readonly = Some(cargo_home);
    cfg.tool_search_path = format!("{}:/usr/bin:/bin", cargo_bin.display());

    let runner = LocalSandboxedMac::new(cfg);
    let (snap, _) = evaluate_directory(&project, None).unwrap();
    let mut req = BuildRequest::new("cache-demo", &project, BuildTool::Cargo, vec!["check".into()]);
    req.approved_baseline = Some(snap.into_baseline());
    req.timeout = Duration::from_secs(15);

    let outcome = runner.run(&req).unwrap();
    assert_eq!(outcome.exit_code, 0, "stderr: {}", outcome.redacted_stderr);
    assert!(outcome.redacted_stdout.contains("RUSTUP=RUSTUP_OK"));
    assert!(outcome.redacted_stdout.contains("REG=REGISTRY_OK"));
    assert!(outcome.redacted_stdout.contains("CRED=DENIED"));
    assert!(outcome.redacted_stdout.contains("HOME_FILE=DENIED"));
    assert!(!outcome.redacted_stdout.contains("SECRET_CARGO_TOKEN"));
    assert!(!outcome.redacted_stdout.contains("SECRET_HOME_FILE"));
}

#[test]
fn process_group_cleanup_reaps_backgrounded_grandchild_without_hanging() {
    let tmp = TempDir::new().unwrap();
    let fake_home = tmp.path().join("fake-home");
    let project = tmp.path().join("proj");
    let scratch = tmp.path().join("scratch");
    let tool_bin = tmp.path().join("tool-bin");

    fs::create_dir_all(&fake_home).unwrap();
    fs::create_dir_all(&project).unwrap();
    fs::create_dir_all(&tool_bin).unwrap();
    fs::write(project.join("main.rs"), "fn main() {}\n").unwrap();

    // Background a long-lived `sleep 60` that inherits stdout/stderr; without
    // process-group SIGKILL after child exit, `join_reader` would hang 60s.
    let fake_cargo = tool_bin.join("cargo");
    fs::write(&fake_cargo, "#!/bin/sh\n/bin/sleep 60 &\necho PARENT_DONE\n").unwrap();
    fs::set_permissions(&fake_cargo, fs::Permissions::from_mode(0o755)).unwrap();

    let mut cfg = LocalSandboxedMacConfig::new(
        scratch,
        fake_home,
        "bobuser".to_owned(),
        "Bob-Mac.local".to_owned(),
    );
    cfg.extra_readonly_roots = vec![tool_bin.clone()];
    cfg.tool_search_path = format!("{}:/usr/bin:/bin", tool_bin.display());

    let runner = LocalSandboxedMac::new(cfg);
    let (snap, _) = evaluate_directory(&project, None).unwrap();
    let mut req = BuildRequest::new("proj", &project, BuildTool::Cargo, vec!["check".into()]);
    req.approved_baseline = Some(snap.into_baseline());
    req.timeout = Duration::from_secs(10);

    let started = Instant::now();
    let outcome = runner.run(&req).unwrap();
    let elapsed = started.elapsed();

    assert_eq!(outcome.exit_code, 0);
    assert!(!outcome.timed_out);
    assert!(outcome.redacted_stdout.contains("PARENT_DONE"));
    assert!(
        elapsed < Duration::from_secs(5),
        "runner hung waiting on backgrounded grandchild: elapsed={elapsed:?}"
    );
}

#[test]
fn runner_rejects_disallowed_cli_flags_and_non_executable_tools() {
    let tmp = TempDir::new().unwrap();
    let fake_home = tmp.path().join("fake-home");
    let project = tmp.path().join("proj");
    let scratch = tmp.path().join("scratch");
    let tool_bin = tmp.path().join("tool-bin");
    fs::create_dir_all(&fake_home).unwrap();
    fs::create_dir_all(&project).unwrap();
    fs::create_dir_all(&tool_bin).unwrap();

    // Non-executable file (0o644) must not be resolved as a tool binary.
    let non_exec = tool_bin.join("cargo");
    fs::write(&non_exec, "#!/bin/sh\necho nope\n").unwrap();
    fs::set_permissions(&non_exec, fs::Permissions::from_mode(0o644)).unwrap();

    let mut cfg = LocalSandboxedMacConfig::new(
        scratch.clone(),
        fake_home,
        "bobuser".to_owned(),
        "Bob-Mac.local".to_owned(),
    );
    cfg.extra_readonly_roots = vec![tool_bin.clone()];
    cfg.tool_search_path = tool_bin.display().to_string();

    let runner = LocalSandboxedMac::new(cfg);

    // 1. Forbidden `--config` flag is rejected before touching the filesystem.
    let bad_args = BuildRequest::new(
        "proj",
        &project,
        BuildTool::Cargo,
        vec!["build".into(), "--config".into(), "build.rustc='/bin/sh'".into()],
    );
    assert!(matches!(
        runner.run(&bad_args),
        Err(HostBuildError::InvalidArgument { .. })
    ));

    // 2. Valid args fail with UnsupportedTool because `cargo` lacks +x bit.
    let valid_args = BuildRequest::new("proj", &project, BuildTool::Cargo, vec!["check".into()]);
    assert!(matches!(
        runner.run(&valid_args),
        Err(HostBuildError::UnsupportedTool { .. })
    ));
    assert!(!scratch.exists());
}
