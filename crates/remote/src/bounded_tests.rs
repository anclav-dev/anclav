use std::ffi::OsStr;
use std::io::Write;
use std::process::{Command, Stdio};

use super::*;

const SHORT: Duration = Duration::from_millis(300);
const SURELY: Duration = Duration::from_secs(10);

fn piped(script: &str) -> Child {
    Command::new("sh")
        .args(["-c", script])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

#[test]
fn a_command_that_never_ends_is_stopped_at_its_limit() {
    let t = Instant::now();
    let e = finish(
        piped("sleep 30"),
        Limits::within(SHORT),
        bytes(Zeroizing::default()),
        &mut |_| {},
    )
    .unwrap_err();
    assert_eq!(
        e.downcast_ref::<TooSlow>(),
        Some(&TooSlow {
            limit: SHORT,
            on_server: false
        })
    );
    assert!(t.elapsed() < SURELY, "{:?}", t.elapsed());
    assert!(e.to_string().contains("stopped waiting"), "{e}");
}

#[test]
fn a_command_that_stops_reading_its_input_is_stopped_too() {
    let t = Instant::now();
    // The writer blocks once the pipe is full; the answer does not wait for it.
    let e = finish(
        piped("exec sleep 30"),
        Limits::within(SHORT),
        bytes(Zeroizing::new(vec![0; 8 * 1024 * 1024])),
        &mut |_| {},
    )
    .unwrap_err();
    assert!(e.downcast_ref::<TooSlow>().is_some(), "{e}");
    assert!(t.elapsed() < SURELY, "{:?}", t.elapsed());
}

#[test]
fn progress_moves_the_limit_and_the_end_of_input_sets_the_last_one() {
    let mut told = Vec::new();
    let feed: Feed = Box::new(|mut stdin, sent| {
        for n in 1..=4 {
            thread::sleep(SHORT / 2);
            stdin.write_all(b"chunk ")?;
            sent(n);
        }
        Ok(())
    });
    let limits = Limits {
        each: SHORT,
        after_input: Some(SURELY),
    };
    // Takes longer than `each` in all and after its input, never between parts.
    let out = finish(piped("cat; sleep 0.5; echo done >&2"), limits, feed, &mut |n| {
        told.push(n);
    })
    .unwrap();
    assert!(out.status.success());
    assert_eq!(out.stdout, b"chunk chunk chunk chunk ");
    assert_eq!(out.stderr, b"done\n");
    assert_eq!(told, [1, 2, 3, 4]);
}

#[test]
fn a_command_without_input_answers_with_its_output() {
    let mut child = piped("echo hi; exit 4");
    drop(child.stdin.take());
    let out = finish(
        child,
        Limits::within(SURELY),
        bytes(Zeroizing::default()),
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(out.status.code(), Some(4));
    assert_eq!(out.stdout, b"hi\n");
}

#[test]
fn broken_pipe_does_not_mask_nonzero_exit_and_stderr() {
    let payload = Zeroizing::new(vec![b'x'; 512 * 1024]);
    let out = finish(
        piped("echo 'remote write failed' >&2; exit 4"),
        Limits::within(SURELY),
        bytes(payload),
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(out.status.code(), Some(4));
    assert_eq!(out.stderr, b"remote write failed\n");
}

#[test]
fn broken_pipe_still_fails_on_zero_exit_and_local_feed_errors_still_propagate() {
    let payload = Zeroizing::new(vec![b'x'; 512 * 1024]);
    let err = finish(
        piped("exit 0"),
        Limits::within(SURELY),
        bytes(payload),
        &mut |_| {},
    )
    .unwrap_err();
    let io_err = err.downcast_ref::<io::Error>().unwrap();
    assert_eq!(io_err.kind(), io::ErrorKind::BrokenPipe);

    let feed: Feed =
        Box::new(|_, _| Err(io::Error::new(io::ErrorKind::PermissionDenied, "local read failed")));
    let err = finish(
        piped("echo 'remote err' >&2; exit 4"),
        Limits::within(SURELY),
        feed,
        &mut |_| {},
    )
    .unwrap_err();
    assert!(err.to_string().contains("local read failed"), "{err}");
}

/// Whether this computer has a `timeout` that takes `-k`, as most servers do.
fn has_timeout() -> bool {
    Command::new("sh")
        .args(["-c", "timeout -k 1 1 true"])
        .stdin(Stdio::null())
        .output()
        .is_ok_and(|o| o.status.success())
}

fn on_this_computer(command: &str, limit: Duration) -> Child {
    piped(&on_server(OsStr::new(command), limit).unwrap().to_string_lossy())
}

#[test]
fn a_command_on_the_server_keeps_its_input_quotes_and_exit_code() {
    let child = on_this_computer(r#"read x; echo "it's $x"; exit 3"#, SURELY);
    let out = finish_on_server(child, SURELY, Zeroizing::new(b"in\n".to_vec())).unwrap();
    assert_eq!(out.status.code(), Some(3));
    assert_eq!(out.stdout, b"it's in\n");
}

#[test]
fn a_command_past_its_limit_is_stopped_on_the_server_with_its_children() {
    let dir = tempfile::tempdir().unwrap();
    let pids = dir.path().join("pids");
    let limit = Duration::from_secs(1);
    let t = Instant::now();
    let script = format!("sleep 30 & echo $! > '{}'; wait", pids.display());
    let e = finish_on_server(on_this_computer(&script, limit), limit, Zeroizing::default()).unwrap_err();
    let slow = *e.downcast_ref::<TooSlow>().unwrap();
    if !has_timeout() {
        // Only this computer's deadline, and a text that says no more.
        assert_eq!(
            slow,
            TooSlow {
                limit,
                on_server: false
            }
        );
        assert!(e.to_string().contains("may still be running"), "{e}");
        return;
    }
    assert_eq!(
        slow,
        TooSlow {
            limit,
            on_server: true
        }
    );
    assert!(e.to_string().contains("stopped there"), "{e}");
    assert!(t.elapsed() < limit + SERVER_SLACK, "{:?}", t.elapsed());
    let child = std::fs::read_to_string(&pids).unwrap();
    // Killed, then reaped by whoever inherited it: a moment.
    let gone = (0..100).any(|_| {
        let alive = Command::new("kill").args(["-0", child.trim()]).output().unwrap();
        thread::sleep(Duration::from_millis(20));
        !alive.status.success()
    });
    assert!(gone, "the background sleep {child} still runs");
}
