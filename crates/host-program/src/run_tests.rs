use std::io::Write as _;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use rustix::process::Pid;

use super::*;

#[test]
fn captures_stdout_and_stderr_and_truncates_without_deadlock() {
    let mut cmd = Command::new("/bin/sh");
    cmd.args(["-c", "printf 'hello'; printf 'err' >&2"]);
    let out = run_bounded(&mut cmd, RunLimits::new(Duration::from_secs(5), 64, 64)).unwrap();
    assert!(out.status.success());
    assert_eq!(out.stdout, b"hello");
    assert_eq!(out.stderr, b"err");
    assert!(!out.stdout_truncated);
    assert!(!out.stderr_truncated);

    // Emit more than pipe buffer (256 KiB) with a tiny cap: must drain and not deadlock.
    let mut big = Command::new("/bin/sh");
    big.args([
        "-c",
        "dd if=/dev/zero bs=1024 count=256 2>/dev/null | tr '\\0' 'x'",
    ]);
    let out = run_bounded(&mut big, RunLimits::new(Duration::from_secs(5), 16, 16)).unwrap();
    assert!(out.status.success());
    assert_eq!(out.stdout, vec![b'x'; 16]);
    assert!(out.stdout_truncated);
}

#[test]
fn timeout_kills_entire_process_group_including_grandchildren() {
    let dir = tempfile::tempdir().unwrap();
    let pid_file = dir.path().join("grandchild.pid");
    let script = format!("sleep 60 & echo $! > '{}'; wait", pid_file.display());
    let mut cmd = Command::new("/bin/sh");
    cmd.args(["-c", &script]);
    let err = run_bounded(&mut cmd, RunLimits::new(Duration::from_millis(250), 64, 64)).unwrap_err();
    assert!(matches!(err, RunError::TimedOut));

    if let Ok(text) = std::fs::read_to_string(&pid_file)
        && let Ok(raw_pid) = text.trim().parse::<i32>()
        && let Some(pid) = Pid::from_raw(raw_pid)
    {
        let deadline = Instant::now() + Duration::from_secs(2);
        while rustix::process::test_kill_process(pid).is_ok() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(
            rustix::process::test_kill_process(pid).is_err(),
            "grandchild {raw_pid} survived process-group kill"
        );
    }
}

#[test]
fn leader_exiting_early_keeps_pgid_pinned_until_pipe_holder_is_killed() {
    let dir = tempfile::tempdir().unwrap();
    let pid_file = dir.path().join("holder.pid");
    // Leader spawns a grandchild that inherits stdout and exits immediately;
    // the leader stays un-reaped until the pipe drain times out so PGID cannot
    // be reused before kill_process_group terminates the grandchild.
    let script = format!("sleep 60 & echo $! > '{}'; exit 0", pid_file.display());
    let mut cmd = Command::new("/bin/sh");
    cmd.args(["-c", &script]);
    let err = run_bounded(&mut cmd, RunLimits::new(Duration::from_millis(250), 64, 64)).unwrap_err();
    assert!(matches!(err, RunError::TimedOut));

    if let Ok(text) = std::fs::read_to_string(&pid_file)
        && let Ok(raw_pid) = text.trim().parse::<i32>()
        && let Some(pid) = Pid::from_raw(raw_pid)
    {
        let deadline = Instant::now() + Duration::from_secs(2);
        while rustix::process::test_kill_process(pid).is_ok() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(
            rustix::process::test_kill_process(pid).is_err(),
            "pipe-holding grandchild {raw_pid} survived kill_process_group"
        );
    }
}

#[test]
fn child_closing_pipes_early_still_enforces_deadline() {
    let mut cmd = Command::new("/bin/sh");
    cmd.args(["-c", "exec >/dev/null 2>&1; sleep 60"]);
    let started = Instant::now();
    let err = run_bounded(&mut cmd, RunLimits::new(Duration::from_millis(200), 64, 64)).unwrap_err();
    assert!(matches!(err, RunError::TimedOut));
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[test]
fn feeds_stdin_and_zeroizing_output_hides_secrets_from_debug() {
    let mut cmd = Command::new("/bin/sh");
    cmd.args(["-c", "cat"]);
    let out = run_bounded_zeroizing_with_stdin(
        &mut cmd,
        RunLimits::new(Duration::from_secs(5), 64, 64),
        |mut stdin| {
            let _ = stdin.write_all(b"super-secret-value");
        },
    )
    .unwrap();
    assert!(out.status.success());
    assert_eq!(out.stdout.as_slice(), b"super-secret-value");
    let dbg = format!("{out:?}");
    assert!(!dbg.contains("super-secret-value"), "{dbg}");
}
