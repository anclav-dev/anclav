//! Unit tests for `LocalFullMac` direct host execution, containment, timeouts, and redaction.

#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use tempfile::TempDir;

use super::*;
use crate::runner::{LocalSandboxedMac, LocalSandboxedMacConfig};
use crate::runner_proc::TIMEOUT_EXIT_CODE;

fn write_exec(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, body).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn full_runner(tool_bin: &Path, fake_home: &Path) -> LocalFullMac {
    let mut cfg = LocalFullMacConfig::new(
        fake_home.to_path_buf(),
        "aliceuser".to_owned(),
        "Alice-Workstation.local".to_owned(),
    );
    cfg.tool_dirs = vec![tool_bin.to_path_buf()];
    LocalFullMac::new(cfg)
}

#[test]
fn local_full_mac_executes_directly_in_project_and_cwd_rel_with_redaction() {
    let tmp = TempDir::new().unwrap();
    let fake_home = tmp.path().join("home");
    let project = fake_home.join("proj");
    let sub = project.join("ios");
    let tool_bin = tmp.path().join("bin");
    fs::create_dir_all(&sub).unwrap();
    fs::create_dir_all(&tool_bin).unwrap();

    write_exec(
        &tool_bin,
        "swift",
        "#!/bin/sh\necho \"PWD=$(pwd)\"\necho \"ARGS=$*\"\necho \"WHO=aliceuser@Alice-Workstation.local\"\n",
    );

    let runner = full_runner(&tool_bin, &fake_home);
    let mut req = BuildRequest::new(
        "proj",
        &project,
        "swift",
        vec!["build".into(), "-c".into(), "release".into()],
    );
    req.cwd_rel = Some(PathBuf::from("ios"));
    req.timeout = Duration::from_secs(10);

    let out = runner.run(&req).unwrap();
    assert_eq!(out.exit_code, 0, "stderr: {}", out.redacted_stderr);
    assert!(!out.timed_out);
    assert!(out.redacted_stdout.contains("PWD=/work/proj/ios"));
    assert!(out.redacted_stdout.contains("ARGS=build -c release"));
    assert!(out.redacted_stdout.contains("WHO=user@workstation"));
    assert!(!out.redacted_stdout.contains("aliceuser"));
    assert!(!out.redacted_stdout.contains("Alice-Workstation"));
}

#[test]
fn local_full_mac_rejects_symlink_project_root_and_escaping_cwd_rel() {
    let tmp = TempDir::new().unwrap();
    let fake_home = tmp.path().join("home");
    let real_proj = tmp.path().join("real-proj");
    let outside = tmp.path().join("outside");
    let link_proj = tmp.path().join("link-proj");
    let tool_bin = tmp.path().join("bin");
    fs::create_dir_all(&fake_home).unwrap();
    fs::create_dir_all(&real_proj).unwrap();
    fs::create_dir_all(&outside).unwrap();
    fs::create_dir_all(&tool_bin).unwrap();
    symlink(&real_proj, &link_proj).unwrap();
    symlink(&outside, real_proj.join("escape-dir")).unwrap();
    write_exec(&tool_bin, "swift", "#!/bin/sh\necho ok\n");

    let runner = full_runner(&tool_bin, &fake_home);

    // Symlinked project root is rejected.
    let req_link = BuildRequest::new("proj", &link_proj, "swift", vec!["build".into()]);
    assert!(matches!(
        runner.run(&req_link),
        Err(HostBuildError::SymlinkEscape { .. })
    ));

    // `..` in cwd_rel is rejected.
    let mut req_dotdot = BuildRequest::new("proj", &real_proj, "swift", vec!["build".into()]);
    req_dotdot.cwd_rel = Some(PathBuf::from("../outside"));
    assert!(matches!(
        runner.run(&req_dotdot),
        Err(HostBuildError::InvalidPath { .. })
    ));

    // Symlinked cwd_rel escaping project root is rejected.
    let mut req_escape = BuildRequest::new("proj", &real_proj, "swift", vec!["build".into()]);
    req_escape.cwd_rel = Some(PathBuf::from("escape-dir"));
    assert!(matches!(
        runner.run(&req_escape),
        Err(HostBuildError::SymlinkEscape { .. })
    ));

    // Skipped VCS/build/node_modules directories are rejected in cwd_rel (including via symlink).
    for skipped in [
        ".git/hooks",
        "target/debug",
        ".build/pkg",
        "DerivedData/app",
        "web/node_modules/pkg",
    ] {
        fs::create_dir_all(real_proj.join(skipped)).unwrap();
        let mut req_skip = BuildRequest::new("proj", &real_proj, "swift", vec!["build".into()]);
        req_skip.cwd_rel = Some(PathBuf::from(skipped));
        assert!(
            matches!(runner.run(&req_skip), Err(HostBuildError::InvalidPath { .. })),
            "expected cwd_rel rejection for {skipped}"
        );
    }
    symlink(".git/hooks", real_proj.join("sneaky")).unwrap();
    let mut req_link_skip = BuildRequest::new("proj", &real_proj, "swift", vec!["build".into()]);
    req_link_skip.cwd_rel = Some(PathBuf::from("sneaky"));
    assert!(matches!(
        runner.run(&req_link_skip),
        Err(HostBuildError::InvalidPath { .. })
    ));
}

#[test]
fn local_full_mac_runs_only_developer_tools_and_keeps_paths_inside_the_project() {
    let tmp = TempDir::new().unwrap();
    let fake_home = tmp.path().join("home");
    let project = tmp.path().join("proj");
    let tool_bin = tmp.path().join("bin");
    let other_bin = tmp.path().join("other-bin");
    fs::create_dir_all(&fake_home).unwrap();
    fs::create_dir_all(&project).unwrap();
    fs::create_dir_all(&tool_bin).unwrap();
    fs::create_dir_all(&other_bin).unwrap();
    write_exec(&tool_bin, "tool", "#!/bin/sh\necho \"RAN=$*\"\n");
    write_exec(&other_bin, "pbpaste", "#!/bin/sh\necho CLIPBOARD\n");

    let mut runner = full_runner(&tool_bin, &fake_home);
    runner.config.tool_search_path = format!("{}:/usr/bin:/bin", other_bin.display());
    let ok = runner
        .run(&BuildRequest::new(
            "proj",
            &project,
            "tool",
            vec!["build/App.app".into()],
        ))
        .unwrap();
    assert!(ok.redacted_stdout.contains("RAN=build/App.app"));

    // On the search path is not among the developer tools; neither is a path.
    for name in ["pbpaste", "/usr/bin/true", "../bin/tool"] {
        let req = BuildRequest::new("proj", &project, name, Vec::new());
        assert!(
            matches!(runner.run(&req), Err(HostBuildError::UnsupportedTool { .. })),
            "{name}"
        );
    }
    for bad in ["../Other.app", "/System/Applications/Calculator.app", "--out=~/x"] {
        let req = BuildRequest::new("proj", &project, "tool", vec![bad.to_owned()]);
        assert!(
            matches!(runner.run(&req), Err(HostBuildError::InvalidArgument { .. })),
            "{bad}"
        );
    }
}

#[test]
fn local_full_mac_kills_process_group_on_timeout_and_caps_output() {
    let tmp = TempDir::new().unwrap();
    let fake_home = tmp.path().join("home");
    let project = tmp.path().join("proj");
    let tool_bin = tmp.path().join("bin");
    fs::create_dir_all(&fake_home).unwrap();
    fs::create_dir_all(&project).unwrap();
    fs::create_dir_all(&tool_bin).unwrap();

    // Child spawns a background sleeper and hangs; timeout must kill the entire process group quickly.
    write_exec(
        &tool_bin,
        "xcodebuild",
        "#!/bin/sh\n/bin/sleep 60 &\necho BEFORE_TIMEOUT\n/bin/sleep 60\n",
    );

    let runner = full_runner(&tool_bin, &fake_home);
    let mut req = BuildRequest::new("proj", &project, "xcodebuild", vec!["-version".into()]);
    req.timeout = Duration::from_secs(1);

    let started = Instant::now();
    let out = runner.run(&req).unwrap();
    let elapsed = started.elapsed();

    assert!(out.timed_out);
    assert_eq!(out.exit_code, TIMEOUT_EXIT_CODE);
    assert!(
        elapsed < Duration::from_secs(5),
        "timeout did not reap process group promptly: {elapsed:?}"
    );

    // Output larger than 512 KiB is strictly capped.
    write_exec(
        &tool_bin,
        "xcrun",
        "#!/bin/sh\n/usr/bin/yes 0123456789abcdef0123456789abcdef | /usr/bin/head -c 700000\n",
    );
    let mut cap_req = BuildRequest::new("proj", &project, "xcrun", vec!["--show-sdk-path".into()]);
    cap_req.timeout = Duration::from_secs(10);
    let cap_out = runner.run(&cap_req).unwrap();
    assert!(cap_out.stdout_truncated);
    assert!(cap_out.redacted_stdout.len() <= FULL_MAX_OUTPUT_BYTES);
}

#[test]
fn restricted_runner_refuses_a_program_that_is_not_a_developer_tool_before_copying() {
    let tmp = TempDir::new().unwrap();
    let scratch = tmp.path().join("scratch");
    let cfg = LocalSandboxedMacConfig::new(
        scratch.clone(),
        tmp.path().join("home"),
        "alice".to_owned(),
        "host".to_owned(),
    );
    let runner = LocalSandboxedMac::new(cfg);
    let req = BuildRequest::new("proj", tmp.path(), "open", vec!["MyApp.app".into()]);
    let err = runner.run(&req).unwrap_err();
    assert!(matches!(err, HostBuildError::UnsupportedTool { .. }), "{err}");
    assert!(!scratch.exists(), "nothing copied");
}

#[test]
fn local_full_mac_populates_host_env_even_under_cleared_vmm_environment() {
    use std::collections::HashMap;
    use std::ffi::OsString;

    let tmp = TempDir::new().unwrap();
    let fake_home = tmp.path().join("home");
    let project = fake_home.join("proj");
    let tool_bin = tmp.path().join("bin");
    fs::create_dir_all(&project).unwrap();
    fs::create_dir_all(&tool_bin).unwrap();
    let canonical_home = fs::canonicalize(&fake_home).unwrap();

    // Without ~/.cargo or ~/.rustup: core env vars are still populated, toolchain vars omitted.
    let runner = full_runner(&tool_bin, &fake_home);
    let cmd = runner.build_command(&tool_bin.join("swift"), &["build".into()], &project);
    let env: HashMap<OsString, Option<OsString>> = cmd
        .get_envs()
        .map(|(k, v)| (k.to_os_string(), v.map(std::ffi::OsStr::to_os_string)))
        .collect();
    assert_eq!(
        env.get(std::ffi::OsStr::new("HOME")),
        Some(&Some(canonical_home.as_os_str().to_os_string()))
    );
    assert_eq!(
        env.get(std::ffi::OsStr::new("USER")),
        Some(&Some(OsString::from("aliceuser")))
    );
    assert_eq!(
        env.get(std::ffi::OsStr::new("LOGNAME")),
        Some(&Some(OsString::from("aliceuser")))
    );
    let tmpdir = env
        .get(std::ffi::OsStr::new("TMPDIR"))
        .and_then(|v| v.as_ref())
        .unwrap();
    assert!(Path::new(tmpdir).is_dir(), "TMPDIR must point to an existing dir");
    assert!(!env.contains_key(std::ffi::OsStr::new("CARGO_HOME")));
    assert!(!env.contains_key(std::ffi::OsStr::new("RUSTUP_HOME")));

    // When ~/.cargo and ~/.rustup exist, CARGO_HOME and RUSTUP_HOME are populated.
    fs::create_dir_all(fake_home.join(".cargo")).unwrap();
    fs::create_dir_all(fake_home.join(".rustup")).unwrap();
    let cmd_with_rust = runner.build_command(&tool_bin.join("cargo"), &["build".into()], &project);
    let env_with_rust: HashMap<OsString, Option<OsString>> = cmd_with_rust
        .get_envs()
        .map(|(k, v)| (k.to_os_string(), v.map(std::ffi::OsStr::to_os_string)))
        .collect();
    assert_eq!(
        env_with_rust.get(std::ffi::OsStr::new("CARGO_HOME")),
        Some(&Some(canonical_home.join(".cargo").into_os_string()))
    );
    assert_eq!(
        env_with_rust.get(std::ffi::OsStr::new("RUSTUP_HOME")),
        Some(&Some(canonical_home.join(".rustup").into_os_string()))
    );
}

#[test]
fn local_full_mac_honors_explicit_program_path_and_rejects_unrunnable_paths() {
    let tmp = TempDir::new().unwrap();
    let fake_home = tmp.path().join("home");
    let project = fake_home.join("proj");
    let custom_dir = tmp.path().join("custom");
    fs::create_dir_all(&project).unwrap();
    fs::create_dir_all(&custom_dir).unwrap();
    let tool = custom_dir.join("hello");
    write_exec(&custom_dir, "hello", "#!/bin/sh\necho FULL_PROGRAM_PATH_OK\n");
    let non_exec = custom_dir.join("notes");
    fs::write(&non_exec, "not executable").unwrap();

    // Runner has NO developer tools configured: program_path still runs.
    let runner = LocalFullMac::new(LocalFullMacConfig::new(
        fake_home,
        "aliceuser".to_owned(),
        "alice-mac.local".to_owned(),
    ));
    let mut req = BuildRequest::new("proj", &project, "hello", vec![]);
    req.program_path = Some(tool);
    req.timeout = Duration::from_secs(10);
    let out = runner.run(&req).unwrap();
    assert_eq!(out.exit_code, 0);
    assert_eq!(out.landlock, None);
    assert!(out.redacted_stdout.contains("FULL_PROGRAM_PATH_OK"));

    for bad in [
        non_exec,
        custom_dir.join("missing"),
        PathBuf::from("relative/tool"),
        custom_dir,
    ] {
        let mut bad_req = BuildRequest::new("proj", &project, "hello", vec![]);
        bad_req.program_path = Some(bad.clone());
        assert!(
            matches!(runner.run(&bad_req), Err(HostBuildError::UnsupportedTool { .. })),
            "expected UnsupportedTool for {}",
            bad.display()
        );
    }
}
