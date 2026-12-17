//! Real macOS Seatbelt & runner hardening tests (nested home caches, process-group
//! grandchild reaping, CLI argument blocking, and non-executable tool rejection).

#![cfg(target_os = "macos")]
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};

use anclav_host_build::{
    BuildRequest, BuildRunner, HostBuildError, LocalSandboxedMac, LocalSandboxedMacConfig, evaluate_directory,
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

    let rustup_marker = rustup_dir.join("toolchains/stable/marker.txt");
    let rustup_settings = rustup_dir.join("settings.toml");
    fs::create_dir_all(rustup_dir.join("toolchains/stable")).unwrap();
    fs::write(
        &rustup_settings,
        "[overrides]\n\"/Users/me/Code/client\" = \"nightly\"\n",
    )
    .unwrap();
    let reg_marker = cargo_reg.join("index.txt");
    let cred_file = cargo_home.join("credentials.toml");
    let home_secret = fake_home.join("personal.txt");
    fs::write(&rustup_marker, "RUSTUP_OK").unwrap();
    fs::write(&reg_marker, "REGISTRY_OK").unwrap();
    fs::write(&cred_file, "SECRET_CARGO_TOKEN").unwrap();
    fs::write(&home_secret, "SECRET_HOME_FILE").unwrap();
    fs::write(project.join("src.rs"), "fn main() {}\n").unwrap();
    fs::write(project.join("Cargo.lock"), "version = 4\n").unwrap();

    // Place mock `cargo` inside `fake_home/.cargo/bin` to prove the proxy runs from
    // the build's own cargo home while the person's registry cache (the build gets
    // only its lock's crates, copied), `.cargo/credentials.toml` and other
    // `fake_home` files stay blocked.
    let fake_cargo = cargo_bin.join("cargo");
    let script = format!(
        "#!/bin/sh\n\
         echo \"RUSTUP=$(/bin/cat \"$RUSTUP_HOME/toolchains/stable/marker.txt\" 2>/dev/null || echo DENIED)\"\n\
         echo \"REAL_RUSTUP=$(/bin/cat \"{}\" 2>/dev/null || echo DENIED)\"\n\
         echo \"OVERRIDES=$(/bin/cat \"{}\" 2>/dev/null || echo DENIED)\"\n\
         echo \"REG=$(/bin/cat \"{}\" 2>/dev/null || echo DENIED)\"\n\
         echo \"CRED=$(/bin/cat \"{}\" 2>/dev/null || echo DENIED)\"\n\
         echo \"HOME_FILE=$(/bin/cat \"{}\" 2>/dev/null || echo DENIED)\"\n",
        fs::canonicalize(&rustup_marker).unwrap().display(),
        fs::canonicalize(&rustup_settings).unwrap().display(),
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
    let mut req = BuildRequest::new("cache-demo", &project, "cargo", vec!["check".into()]);
    req.approved_baseline = Some(snap.into_baseline());
    req.timeout = Duration::from_secs(15);

    let outcome = runner.run(&req).unwrap();
    assert_eq!(outcome.exit_code, 0, "stderr: {}", outcome.redacted_stderr);
    // The toolchains are read from their clone, never where they lie in the home.
    assert!(
        outcome.redacted_stdout.lines().any(|l| l == "RUSTUP=RUSTUP_OK"),
        "{}",
        outcome.redacted_stdout
    );
    assert!(outcome.redacted_stdout.contains("REAL_RUSTUP=DENIED"));
    assert!(outcome.redacted_stdout.contains("REG=DENIED"));
    assert!(
        outcome.redacted_stdout.contains("OVERRIDES=DENIED"),
        "{}",
        outcome.redacted_stdout
    );
    assert!(outcome.redacted_stdout.contains("CRED=DENIED"));
    assert!(outcome.redacted_stdout.contains("HOME_FILE=DENIED"));
    assert!(!outcome.redacted_stdout.contains("SECRET_CARGO_TOKEN"));
    assert!(!outcome.redacted_stdout.contains("SECRET_HOME_FILE"));
    assert!(!outcome.redacted_stdout.contains("REGISTRY_OK"));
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
    // process-group SIGKILL after child exit, the output would wait for it.
    let fake_cargo = tool_bin.join("cargo");
    fs::write(&fake_cargo, "#!/bin/sh\n/bin/sleep 60 &\necho PARENT_DONE\n").unwrap();
    fs::set_permissions(&fake_cargo, fs::Permissions::from_mode(0o755)).unwrap();

    let mut cfg = LocalSandboxedMacConfig::new(
        scratch,
        fake_home,
        "bobuser".to_owned(),
        "Bob-Mac.local".to_owned(),
    );
    cfg.tool_dirs = vec![tool_bin.clone()];

    let runner = LocalSandboxedMac::new(cfg);
    let (snap, _) = evaluate_directory(&project, None).unwrap();
    let mut req = BuildRequest::new("proj", &project, "cargo", vec!["check".into()]);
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
fn runner_rejects_paths_outside_the_project_and_non_executable_tools() {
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
    cfg.tool_dirs = vec![tool_bin.clone()];

    let runner = LocalSandboxedMac::new(cfg);

    // 1. A path outside the project is rejected before touching the filesystem.
    let bad_args = BuildRequest::new(
        "proj",
        &project,
        "cargo",
        vec!["build".into(), "--config".into(), "build.rustc=/bin/sh".into()],
    );
    assert!(matches!(
        runner.run(&bad_args),
        Err(HostBuildError::InvalidArgument { .. })
    ));

    // 2. Valid args fail with UnsupportedTool because `cargo` lacks +x bit.
    let valid_args = BuildRequest::new("proj", &project, "cargo", vec!["check".into()]);
    assert!(matches!(
        runner.run(&valid_args),
        Err(HostBuildError::UnsupportedTool { .. })
    ));
    assert!(!scratch.exists());
}

#[test]
fn a_program_outside_the_developer_tools_is_refused_before_anything_runs() {
    let tmp = TempDir::new().unwrap();
    let project = tmp.path().join("proj");
    let scratch = tmp.path().join("scratch");
    let marker = tmp.path().join("ran");
    fs::create_dir_all(&project).unwrap();
    // A sandbox-exec that leaves a mark if anything is started at all.
    let spy = tmp.path().join("sandbox-exec");
    fs::write(&spy, format!("#!/bin/sh\ntouch {}\n", marker.display())).unwrap();
    fs::set_permissions(&spy, fs::Permissions::from_mode(0o755)).unwrap();
    let mut cfg = LocalSandboxedMacConfig::new(
        scratch.clone(),
        tmp.path().join("home"),
        "u".into(),
        "h.local".into(),
    );
    cfg.sandbox_exec_path = spy;
    // On the build's search path, yet not a developer tool.
    cfg.tool_search_path = "/usr/bin:/bin".into();
    let runner = LocalSandboxedMac::new(cfg);
    for name in ["pbpaste", "sh", "/bin/sh", "security"] {
        let refused = runner.run(&BuildRequest::new("proj", &project, name, Vec::new()));
        assert!(
            matches!(refused, Err(HostBuildError::UnsupportedTool { .. })),
            "{name}: {refused:?}"
        );
    }
    assert!(!marker.exists(), "nothing was started");
    assert!(!scratch.exists(), "nothing was copied");
}

#[test]
fn a_sandboxed_process_that_leaves_the_run_at_once_and_keeps_its_output_is_killed() {
    let tmp = TempDir::new().unwrap();
    let fake_home = tmp.path().join("fake-home");
    let project = tmp.path().join("proj");
    let tool_bin = tmp.path().join("tool-bin");
    for dir in [&fake_home, &project, &tool_bin] {
        fs::create_dir_all(dir).unwrap();
    }
    fs::write(project.join("main.rs"), "fn main() {}\n").unwrap();
    // A session of its own, its parent gone before the first look at the
    // process table, stdout kept open.
    let fake_cargo = tool_bin.join("cargo");
    let script = "#!/bin/sh\n/usr/bin/perl -MPOSIX -e '$| = 1; fork and exit; POSIX::setsid(); \
                  fork and exit; print \"LEFT=$$\\n\"; sleep 300'\necho ROOT_DONE\n";
    fs::write(&fake_cargo, script).unwrap();
    fs::set_permissions(&fake_cargo, fs::Permissions::from_mode(0o755)).unwrap();
    let mut cfg = LocalSandboxedMacConfig::new(
        tmp.path().join("scratch"),
        fake_home,
        "bobuser".to_owned(),
        "Bob-Mac.local".to_owned(),
    );
    cfg.tool_dirs = vec![tool_bin];
    let (snap, _) = evaluate_directory(&project, None).unwrap();
    let mut req = BuildRequest::new("proj", &project, "cargo", vec!["check".into()]);
    req.approved_baseline = Some(snap.into_baseline());
    req.timeout = Duration::from_secs(60);
    let started = Instant::now();
    let outcome = LocalSandboxedMac::new(cfg).run(&req).unwrap();
    assert!(
        started.elapsed() < Duration::from_secs(15),
        "{:?}",
        started.elapsed()
    );
    let out = &outcome.redacted_stdout;
    assert!(out.contains("ROOT_DONE"), "{out}");
    let left: i32 = out
        .lines()
        .find_map(|l| l.strip_prefix("LEFT="))
        .unwrap_or_else(|| panic!("the left process ran: {out}"))
        .parse()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    // `kill -0` fails once the process is gone.
    while std::process::Command::new("/bin/kill")
        .args(["-0", &left.to_string()])
        .status()
        .unwrap()
        .success()
    {
        assert!(Instant::now() < deadline, "process {left} outlived its run");
        std::thread::sleep(Duration::from_millis(20));
    }
}
