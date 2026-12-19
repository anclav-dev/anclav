#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use super::*;

fn row(pid: i32, parent: i32, group: i32) -> Row {
    Row {
        pid,
        ppid: parent,
        pgid: group,
        started: format!("start-{pid}"),
    }
}

#[test]
fn the_table_reads_as_ps_prints_it() {
    let rows = parse("  41     1    41 Wed Dec 17 10:00:00 2026\nbad line\n 42 41 41 \n");
    assert_eq!(
        rows,
        vec![Row {
            pid: 41,
            ppid: 1,
            pgid: 41,
            started: "Wed Dec 17 10:00:00 2026".into(),
        }]
    );
}

#[test]
fn lstart_parses_and_orders_chronologically() {
    let epoch = StartTime::parse("Thu Jan  1 00:00:00 1970").unwrap();
    assert_eq!(epoch.as_unix_secs(), 0);
    let leap = StartTime::parse("Tue Feb 29 00:00:00 2000").unwrap();
    let after_leap = StartTime::parse("Wed Mar  1 00:00:00 2000").unwrap();
    assert_eq!(leap.add_secs(86_400), after_leap);

    let earlier = StartTime::parse("Fri Jan  5 09:05:03 2026").unwrap();
    let later = StartTime::parse("Wed Dec 17 10:00:00 2026").unwrap();
    let same = StartTime::parse("Fri Jan 5 09:05:03 2026").unwrap();
    assert_eq!(earlier, same);
    assert!(earlier < later);
    for bad in [
        "",
        "12345",
        "Wed Foo 17 10:00:00 2026",
        "Wed Dec 32 10:00:00 2026",
        "Wed Dec 17 25:00:00 2026",
        "Wed Dec 17 10:00:00 2026 extra",
    ] {
        assert!(StartTime::parse(bad).is_none(), "{bad:?} should not parse");
    }
}

#[test]
fn descendants_are_followed_through_new_groups_and_unrelated_processes_are_not() {
    let mut run = Descendants::of(100);
    // 101: in the group; 102: its child in a group of its own; 103: 102's child;
    // 200: unrelated; 201: unrelated child of launchd.
    run.learn(&[
        row(103, 102, 102),
        row(102, 101, 102),
        row(101, 100, 100),
        row(200, 1, 200),
        row(201, 1, 201),
    ]);
    assert!(run.knows(101) && run.knows(102) && run.knows(103));
    assert!(!run.knows(200) && !run.knows(201) && !run.knows(100));
}

#[test]
fn a_real_run_that_leaves_its_group_ends_with_it() {
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    // The child starts a grandchild in a group of its own, then waits.
    let mut child = Command::new("/bin/sh")
        .args(["-c", "set -m; /bin/sleep 300 & echo $! ; wait"])
        .stdout(Stdio::piped())
        .process_group(0)
        .spawn()
        .unwrap();
    let mut first = String::new();
    std::io::BufRead::read_line(
        &mut std::io::BufReader::new(child.stdout.take().unwrap()),
        &mut first,
    )
    .unwrap();
    let grandchild: i32 = first.trim().parse().unwrap();
    let mut run = Descendants::of(child.id());
    run.observe();
    assert!(run.knows(grandchild), "followed into its own group");
    run.kill_all();
    let _ = child.wait();
    let gone = Instant::now() + Duration::from_secs(5);
    while Pid::from_raw(grandchild).is_some_and(|p| rustix::process::test_kill_process(p).is_ok()) {
        assert!(Instant::now() < gone, "the grandchild outlived the run");
        std::thread::sleep(Duration::from_millis(20));
    }
}
