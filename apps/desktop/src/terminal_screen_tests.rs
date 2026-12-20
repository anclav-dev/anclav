use std::sync::Arc;

use super::*;
use crate::terminal_past::PAST_BYTES;

fn sink() -> (Sink, Arc<Mutex<Vec<Shown>>>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let into = Arc::clone(&seen);
    (
        Box::new(move |s| {
            into.lock().unwrap().push(s);
            true
        }),
        seen,
    )
}

#[test]
fn a_window_that_takes_a_shell_over_sees_its_past_and_the_other_is_told() {
    let screens = Screens::default();
    let (main, _) = sink();
    assert_eq!(screens.attach("p", "main", true, main), Attach::Missing);
    let (main, main_seen2) = sink();
    screens.add("p", 7, "main", main);
    screens.output("p", 7, b"hello\n");
    let (window, window_seen) = sink();
    assert_eq!(screens.attach("p", "terminal-p", false, window), Attach::Shown(7));
    assert_eq!(
        *main_seen2.lock().unwrap(),
        [Shown::Output(b"hello\n".to_vec()), Shown::Away]
    );
    assert_eq!(*window_seen.lock().unwrap(), [Shown::Output(b"hello\n".to_vec())]);
    let (again, _) = sink();
    assert_eq!(screens.attach("p", "main", true, again), Attach::Away(7));
    screens.leave("terminal-p");
    let (back, back_seen) = sink();
    assert_eq!(screens.attach("p", "main", true, back), Attach::Shown(7));
    assert_eq!(*back_seen.lock().unwrap(), [Shown::Output(b"hello\n".to_vec())]);
}

#[test]
fn the_past_is_kept_from_a_lines_start_and_bounded() {
    let screens = Screens::default();
    let (s, _) = sink();
    screens.add("p", 1, "main", s);
    let line = [b'x'; 1023].iter().copied().chain([b'\n']).collect::<Vec<u8>>();
    for _ in 0..(PAST_BYTES / line.len() + 3) {
        screens.output("p", 1, &line);
    }
    let all = locked(&screens.all);
    let past = &all["p"].past;
    assert!(past.len() <= PAST_BYTES);
    assert_eq!(past.front(), Some(&b'x'));
}

#[test]
fn output_without_line_ends_is_cut_once_per_trim_not_per_chunk() {
    let screens = Screens::default();
    screens.add("p", 1, "main", Box::new(|_| true));
    let (chunk, mut cuts) = ([b'x'; 4096], 0);
    for _ in 0..10_000 {
        let before = locked(&screens.all)["p"].past.len();
        screens.output("p", 1, &chunk);
        cuts += usize::from(locked(&screens.all)["p"].past.len() < before + chunk.len());
    }
    assert!(
        cuts <= 10_000 * chunk.len() / terminal_past::TRIM + 1,
        "{cuts} cuts"
    );
}

/// Whether `wait_drawn` returns within a moment, run on its own thread.
fn reads_on(screens: &Arc<Screens>) -> std::sync::mpsc::Receiver<()> {
    let (done, rx) = std::sync::mpsc::channel();
    let screens = Arc::clone(screens);
    std::thread::spawn(move || {
        screens.wait_drawn("p", 1);
        let _ = done.send(());
    });
    rx
}

#[test]
fn output_waits_for_its_window_to_draw_it() {
    let moment = std::time::Duration::from_millis(200);
    let screens = Arc::new(Screens::default());
    let (s, _) = sink();
    screens.add("p", 1, "main", s);
    screens.output("p", 1, &vec![b'y'; AHEAD]);
    reads_on(&screens).recv_timeout(moment).expect("not ahead yet");
    screens.output("p", 1, b"y");
    let held = reads_on(&screens);
    assert!(held.recv_timeout(moment).is_err(), "held back");
    screens.drawn("terminal-p", 1, AHEAD);
    assert!(
        held.recv_timeout(moment).is_err(),
        "another window's word changes nothing"
    );
    screens.drawn("main", 1, AHEAD - RESUME);
    assert!(held.recv_timeout(moment).is_err(), "not yet close enough");
    screens.drawn("main", 1, 2);
    held.recv_timeout(moment).expect("caught up");

    // A window that goes away, or an ending shell, holds nothing back.
    screens.output("p", 1, &vec![b'y'; AHEAD + 1]);
    let held = reads_on(&screens);
    screens.leave("main");
    held.recv_timeout(moment).expect("shown nowhere");
    let (s, _) = sink();
    assert_eq!(screens.attach("p", "main", true, s), Attach::Shown(1));
    // Its past is drawn first: counted, within the bound (cut below it at once).
    let past = locked(&screens.all)["p"].past.len();
    assert!(past <= PAST_BYTES);
    screens.output("p", 1, &vec![b'y'; AHEAD - past + 1]);
    let held = reads_on(&screens);
    assert!(held.recv_timeout(moment).is_err(), "the past and what follows");
    screens.ending(1);
    held.recv_timeout(moment).expect("ending");
}

#[test]
fn an_ended_shell_is_forgotten_and_a_gone_window_is_dropped() {
    let screens = Screens::default();
    screens.add("p", 1, "main", Box::new(|_| false));
    screens.output("p", 1, b"x");
    assert_eq!(screens.unseen_or_shown_in("main"), [1], "shown nowhere now");
    assert!(screens.unseen_or_shown_in("terminal-q").contains(&1));
    screens.ended("p", 2, None);
    assert_eq!(locked(&screens.all).get("p").map(|s| s.key), Some(1));
    screens.ended("p", 1, Some(0));
    assert!(locked(&screens.all).get("p").is_none());
}

#[test]
fn taking_a_screen_removes_it_and_wakes_waiters() {
    let moment = std::time::Duration::from_millis(200);
    let screens = Arc::new(Screens::default());
    let (s, _) = sink();
    screens.add("p", 1, "terminal-p", s);
    screens.output("p", 1, &vec![b'z'; AHEAD + 1]);
    let held = reads_on(&screens);
    assert!(held.recv_timeout(moment).is_err(), "held back");

    assert_eq!(screens.take("p"), Some(1));
    held.recv_timeout(moment).expect("taking wakes waiter");
    assert!(locked(&screens.all).get("p").is_none());
    assert_eq!(screens.take("p"), None);
}
