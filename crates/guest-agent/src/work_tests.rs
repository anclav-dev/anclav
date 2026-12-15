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
