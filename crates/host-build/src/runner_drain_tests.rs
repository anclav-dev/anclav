#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use std::process::{Command, Stdio};
use std::time::Instant;

use super::*;

#[test]
fn the_pipes_other_ends_and_who_holds_them_read_as_lsof_prints_them() {
    let mine = "p500\nf5\nd0x1111\nn->0xaaaa\nf7\nd0x2222\nn->0xbbbb\n";
    assert_eq!(write_ends(mine), vec!["0xaaaa".to_owned(), "0xbbbb".to_owned()]);
    let all = "p500\nd0x1111\nn->0xaaaa\np601\nd0xaaaa\nn->0x1111\nd0xaaaa\n\
               p602\nd0xcccc\nn/dev/null\np603\nd0xbbbb\n";
    assert_eq!(holding(all, &write_ends(mine)), vec![601, 603]);
    assert!(holding(all, &[]).is_empty());
}

#[test]
fn output_is_read_to_its_end_and_cut_at_the_cap() {
    let mut child = Command::new("/bin/sh")
        .args(["-c", "printf 0123456789; printf err >&2"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut drain = Drain::new(child.stdout.take(), child.stderr.take(), 4);
    let until = Instant::now() + Duration::from_secs(10);
    while drain.open() && Instant::now() < until {
        drain.pump(Duration::from_millis(10));
    }
    child.wait().unwrap();
    let [(out, out_cut), (err, err_cut)] = drain.finish();
    assert_eq!((out.as_slice(), out_cut), (b"0123".as_slice(), true));
    assert_eq!((err.as_slice(), err_cut), (b"err".as_slice(), false));
}

/// macOS: the pipes' holders are found through `lsof`'s macOS output.
#[cfg(target_os = "macos")]
#[test]
fn a_pipe_someone_else_keeps_open_is_found_killed_and_closed_as_cut_short() {
    let began = Instant::now();
    // The shell leaves a sleep holding stdout and ends.
    let mut child = Command::new("/bin/sh")
        .args(["-c", "echo started; /bin/sleep 300 & echo $!"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child.wait().unwrap();
    let mut drain = Drain::new(child.stdout.take(), None, 1024);
    let until = Instant::now() + Duration::from_millis(300);
    while Instant::now() < until {
        drain.pump(Duration::from_millis(10));
    }
    assert!(drain.open(), "the sleep holds the pipe");
    kill_holders(&drain, began.elapsed());
    let until = Instant::now() + Duration::from_secs(10);
    while drain.open() && Instant::now() < until {
        drain.pump(Duration::from_millis(10));
    }
    assert!(!drain.open(), "the holder was killed, so the pipe ended");
    let [(out, _), _] = drain.finish();
    assert!(String::from_utf8_lossy(&out).starts_with("started\n"));
}

#[test]
fn only_holders_that_started_within_the_run_are_named() {
    let ps = "  11     00:05\n  12  01:02:03\n  13 2-00:00:01\nbad\n  14\n";
    assert_eq!(started_within(ps, Duration::from_secs(10)), vec![11]);
    assert_eq!(started_within(ps, Duration::from_secs(3_723)), vec![11, 12]);
    assert_eq!(elapsed("2-00:00:01"), Some(172_801));
    assert_eq!(elapsed("x"), None);
}
