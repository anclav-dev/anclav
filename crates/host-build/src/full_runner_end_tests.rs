//! A Full-mode run ends whole: what it started is killed at its end and when it
//! is stopped, and the climb rule counts real levels.

#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rustix::process::{Pid, test_kill_process};
use tempfile::TempDir;

use super::*;

/// A project, a tool folder with `tool` running `body`, and a runner for them.
fn setup(body: &str) -> (TempDir, PathBuf, LocalFullMac) {
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().join("home");
    let project = home.join("proj");
    let bin = tmp.path().join("bin");
    fs::create_dir_all(&project).unwrap();
    fs::create_dir_all(&bin).unwrap();
    fs::write(bin.join("tool"), format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(bin.join("tool"), fs::Permissions::from_mode(0o755)).unwrap();
    let mut cfg = LocalFullMacConfig::new(home, "alice".into(), "host".into());
    cfg.tool_dirs = vec![bin];
    (tmp, project, LocalFullMac::new(cfg))
}

/// Waits until the process numbered in `file` is gone.
fn gone(file: &Path) {
    let pid: i32 = fs::read_to_string(file).unwrap().trim().parse().unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while Pid::from_raw(pid).is_some_and(|p| test_kill_process(p).is_ok()) {
        assert!(Instant::now() < deadline, "process {pid} outlived its run");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn what_a_run_starts_in_a_group_of_its_own_ends_with_the_run() {
    // Job control puts the background sleep in a group of its own.
    let (_tmp, project, runner) = setup("set -m\n/bin/sleep 300 &\necho $! > left.pid\nsleep 2");
    let mut req = BuildRequest::new("proj", &project, "tool", vec![]);
    req.timeout = Duration::from_secs(20);
    assert_eq!(runner.run(&req).unwrap().exit_code, 0);
    gone(&project.join("left.pid"));
}

#[test]
fn a_stopped_run_ends_at_once_with_everything_it_started() {
    let (_tmp, project, runner) = setup("set -m\n/bin/sleep 300 &\necho $! > left.pid\nsleep 300");
    let stop = Arc::new(AtomicBool::new(false));
    let mut req = BuildRequest::new("proj", &project, "tool", vec![]);
    req.timeout = Duration::from_secs(60);
    req.stop = Some(Arc::clone(&stop));
    let flag = Arc::clone(&stop);
    let pid_file = project.join("left.pid");
    let watch = pid_file.clone();
    std::thread::spawn(move || {
        while !watch.exists() {
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::sleep(Duration::from_millis(1500));
        flag.store(true, Ordering::Release);
    });
    let started = Instant::now();
    assert!(matches!(runner.run(&req), Err(HostBuildError::Stopped)));
    assert!(started.elapsed() < Duration::from_secs(30));
    gone(&pid_file);
}

#[test]
fn the_climb_rule_counts_from_where_a_link_really_leads() {
    let (_tmp, project, runner) = setup("exit 0");
    symlink(".", project.join("d")).unwrap();
    let mut req = BuildRequest::new("proj", &project, "tool", vec!["../../x".into()]);
    // `d/d/d` is the project's root itself: `../../x` climbs out of it.
    req.cwd_rel = Some(PathBuf::from("d/d/d"));
    assert!(matches!(
        runner.run(&req),
        Err(HostBuildError::InvalidArgument { .. })
    ));
}

/// macOS: the pipes' holders are found through `lsof`'s macOS output.
#[cfg(target_os = "macos")]
#[test]
fn a_process_that_leaves_the_run_at_once_and_keeps_its_output_neither_hangs_it_nor_outlives_it() {
    // Forks, makes a session of its own and forks again (its parent gone before
    // the first look at the process table), keeping stdout open.
    let (_tmp, project, runner) = setup(
        "/usr/bin/perl -MPOSIX -e 'fork and exit; POSIX::setsid(); fork and exit; \
         open(F, \">left.pid\"); print F $$; close F; sleep 300'\necho root done",
    );
    let mut req = BuildRequest::new("proj", &project, "tool", vec![]);
    req.timeout = Duration::from_secs(60);
    let started = Instant::now();
    let outcome = runner.run(&req).unwrap();
    assert!(
        started.elapsed() < Duration::from_secs(15),
        "the run waited for what it left: {:?}",
        started.elapsed()
    );
    assert_eq!(outcome.exit_code, 0);
    assert!(outcome.redacted_stdout.contains("root done"));
    gone(&project.join("left.pid"));
}
