use std::sync::mpsc;

use super::*;

/// Long enough for any of these to happen on a loaded machine.
const SURELY: Duration = Duration::from_secs(10);
/// A limit the tests reach on purpose.
const SHORT: Duration = Duration::from_millis(300);

/// A program that stops itself, as a browser stopped with SIGSTOP: it never
/// ends on its own and takes no signal but SIGKILL.
fn stopped() -> Command {
    let mut c = Command::new("sh");
    c.args(["-c", "kill -STOP $$; echo never"]);
    c
}

#[test]
fn a_stopped_program_is_killed_at_its_deadline() {
    let t = Instant::now();
    let e = output_by(&mut stopped(), None, &Deadline::after(SHORT)).unwrap_err();
    assert_eq!(e.downcast_ref::<TimedOut>(), Some(&TimedOut { limit: SHORT }));
    assert!(t.elapsed() < SURELY, "{:?}", t.elapsed());
    assert_eq!(short(&e.context("the browser's layer")), "timed out after 0.3 s");
}

#[test]
fn a_program_gets_its_input_and_gives_its_output() {
    let out = output_by(
        Command::new("cat").arg("-"),
        Some(b"cookie=secret".to_vec()),
        &Deadline::after(SURELY),
    )
    .unwrap();
    assert!(out.status.success());
    assert_eq!(out.stdout, b"cookie=secret");
}

#[test]
fn a_hung_browser_job_holds_up_neither_the_channel_nor_other_lanes() {
    let browser = Lane::new("test-browser").unwrap();
    let harness = Lane::new("test-harness").unwrap();
    let (done, finished) = mpsc::channel();
    // The browser hangs on a stopped program; the channel hands on what comes next.
    let t = Instant::now();
    let d = done.clone();
    browser.push("browser open", SHORT, move |deadline| {
        let r = output_by(&mut stopped(), None, deadline).map(drop);
        d.send(("open", r.is_err())).unwrap();
        r
    });
    let d = done.clone();
    browser.push("browser close", SURELY, move |_| {
        d.send(("close", false)).unwrap();
        Ok(())
    });
    harness.push("install", SURELY, move |_| {
        done.send(("install", false)).unwrap();
        Ok(())
    });
    assert!(t.elapsed() < SHORT, "pushing never waits: {:?}", t.elapsed());
    let order: Vec<_> = (0..3).map(|_| finished.recv_timeout(SURELY).unwrap()).collect();
    assert_eq!(order[0], ("install", false), "the other lane went on: {order:?}");
    // The browser's own jobs keep their order; the hung one ended at its limit.
    assert_eq!(order[1..], [("open", true), ("close", false)]);
}

#[test]
fn a_job_that_waited_past_its_deadline_gives_up_at_once() {
    let lane = Lane::new("test-lane").unwrap();
    let (release, hold) = mpsc::channel::<()>();
    let (done, finished) = mpsc::channel();
    lane.push("first", SURELY, move |_| {
        let _ = hold.recv_timeout(SURELY);
        Ok(())
    });
    lane.push("second", SHORT, move |deadline| {
        done.send(deadline.left().map(drop)).unwrap();
        Ok(())
    });
    thread::sleep(SHORT * 2);
    release.send(()).unwrap();
    let left = finished.recv_timeout(SURELY).unwrap();
    assert_eq!(left, Err(TimedOut { limit: SHORT }));
}

#[test]
fn output_is_capped_at_max_output() {
    let mut cmd = Command::new("sh");
    // Write 6 MiB (> 4 MiB MAX_OUTPUT) to stdout; drain must cap and close the pipe.
    cmd.args(["-c", "dd if=/dev/zero bs=65536 count=96 2>/dev/null"]);
    let out = output_by(&mut cmd, None, &Deadline::after(SURELY)).unwrap();
    assert_eq!(out.stdout.len(), usize::try_from(MAX_OUTPUT).unwrap());
}

#[test]
fn grandchild_holding_pipe_open_times_out_at_deadline() {
    let mut cmd = Command::new("sh");
    // Child exits immediately while background grandchild keeps stdout open past SHORT.
    cmd.args(["-c", "sleep 5 & exit 0"]);
    let t = Instant::now();
    let e = output_by(&mut cmd, None, &Deadline::after(SHORT)).unwrap_err();
    assert_eq!(e.downcast_ref::<TimedOut>(), Some(&TimedOut { limit: SHORT }));
    assert!(
        t.elapsed() < Duration::from_secs(2),
        "open pipe must time out at deadline, took {:?}",
        t.elapsed()
    );
}

#[test]
fn a_download_past_its_deadline_is_killed_with_its_children_and_frees_its_lane() {
    let lane = Lane::new("test-harness").unwrap();
    let (done, finished) = mpsc::channel();
    let d = done.clone();
    let dir = tempfile::tempdir().unwrap();
    let pid_file = dir.path().join("child");
    let script = format!("sleep 30 & echo $! > '{}'; sleep 30", pid_file.display());
    let t = Instant::now();
    lane.push("install", SHORT, move |deadline| {
        let mut ticks = 0;
        // A transfer that never ends, with a child of its own (as curl's resolver).
        let mut slow = Command::new("sh");
        slow.args(["-c", &script]);
        let r = run_ticking(&mut slow, deadline, Duration::from_millis(20), || ticks += 1);
        d.send((
            "install",
            r.map(drop).map_err(|e| e.downcast::<TimedOut>().ok()),
            ticks > 0,
        ))
        .unwrap();
        Ok(())
    });
    lane.push("remove", SURELY, move |_| {
        done.send(("remove", Ok(()), false)).unwrap();
        Ok(())
    });
    let first = finished.recv_timeout(SURELY).unwrap();
    assert_eq!(first.0, "install");
    assert_eq!(first.1, Err(Some(TimedOut { limit: SHORT })));
    assert!(first.2, "progress was told while it ran");
    let second = finished.recv_timeout(SURELY).unwrap();
    assert_eq!(second, ("remove", Ok(()), false));
    assert!(t.elapsed() < SURELY, "{:?}", t.elapsed());
    // The child went with it (reaped by whoever inherited it a moment later).
    let child = std::fs::read_to_string(&pid_file).unwrap();
    let gone = (0..100).any(|_| {
        let alive = Command::new("kill").args(["-0", child.trim()]).status().unwrap();
        thread::sleep(Duration::from_millis(20));
        !alive.success()
    });
    assert!(gone, "the transfer's child {child} still runs");
}

#[test]
fn a_step_brought_forward_ends_at_its_own_time_and_never_past_the_job() {
    let job = Deadline::after(SURELY);
    let step = job.within(SHORT);
    let t = Instant::now();
    let e = run_ticking(
        Command::new("sleep").arg("30"),
        &step,
        Duration::from_millis(20),
        || {},
    )
    .unwrap_err();
    assert!(e.downcast_ref::<TimedOut>().is_some(), "{e}");
    assert!(t.elapsed() < SURELY / 2, "{:?}", t.elapsed());
    assert!(job.left().is_ok(), "the job keeps its own time");
    let late = Deadline::after(SHORT).within(SURELY);
    assert!(late.left().unwrap() <= SHORT);
}

#[test]
fn a_program_that_ends_in_time_gives_its_status() {
    let status = run_ticking(
        Command::new("sh").args(["-c", "exit 3"]),
        &Deadline::after(SURELY),
        Duration::from_millis(10),
        || {},
    )
    .unwrap();
    assert_eq!(status.code(), Some(3));
}
