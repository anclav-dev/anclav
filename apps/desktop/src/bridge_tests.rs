use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use super::*;

/// Counts how often a peer was ended.
#[derive(Debug, Clone, Default)]
struct Ends(Arc<AtomicUsize>);

impl Ends {
    fn end(&self) -> End {
        let n = Arc::clone(&self.0);
        Box::new(move || {
            n.fetch_add(1, Ordering::Relaxed);
        })
    }
    fn count(&self) -> usize {
        self.0.load(Ordering::Relaxed)
    }
}

/// A peer that never reads: every write waits until the test ends.
struct Stuck(Mutex<Receiver<()>>);

impl Write for Stuck {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        let _ = self.0.lock().unwrap().recv();
        Err(std::io::ErrorKind::BrokenPipe.into())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A peer that reads: what it got, in order.
struct Reads(std::sync::mpsc::Sender<Vec<u8>>);

impl Write for Reads {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        let _ = self.0.send(b.to_vec());
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn keys(b: &[u8]) -> Input {
    Input::Bytes(b.to_vec())
}

#[test]
fn a_shell_that_stops_reading_holds_up_only_its_own_keys() {
    let shells = Arc::new(Bridges::new(Code::Failed));
    let (release, never) = channel();
    let ends = Ends::default();
    let stuck = shells
        .add(
            "a",
            Box::new(Stuck(Mutex::new(never))),
            None,
            ends.end(),
            WhenFull::Wait,
        )
        .unwrap();
    let (got, reads) = channel();
    let live = shells
        .add(
            "a",
            Box::new(Reads(got)),
            Some(Box::new(|_| {})),
            ends.end(),
            WhenFull::Wait,
        )
        .unwrap();
    // Fill the stuck shell's queue and wait on it from another thread.
    let typing = {
        let shells = Arc::clone(&shells);
        std::thread::spawn(move || {
            for _ in 0..QUEUED + 2 {
                let _ = shells.send(stuck, keys(b"x"));
            }
        })
    };
    std::thread::sleep(Duration::from_millis(100));
    assert!(!typing.is_finished(), "the stuck shell's writes wait");
    shells.send(live, keys(b"ls\n")).unwrap();
    shells.send(live, Input::Size(PtySize::default())).unwrap();
    shells.send(live, keys(b"pwd\n")).unwrap();
    assert_eq!(reads.recv_timeout(Duration::from_secs(2)).unwrap(), b"ls\n");
    assert_eq!(reads.recv_timeout(Duration::from_secs(2)).unwrap(), b"pwd\n");
    // Closing it ends the wait.
    shells.close(stuck);
    drop(release);
    typing.join().unwrap();
    assert!(shells.send(stuck, keys(b"x")).is_err());
    assert_eq!(ends.count(), 1);
}

#[test]
fn a_screen_that_stops_reading_is_closed_instead_of_waited_for() {
    let views = Bridges::new(Code::Failed);
    let (_release, never) = channel();
    let ends = Ends::default();
    let stuck = views
        .add(
            "a",
            Box::new(Stuck(Mutex::new(never))),
            None,
            ends.end(),
            WhenFull::Close,
        )
        .unwrap();
    // One write in the thread, the queue full behind it, then one too many.
    let sent = (0..QUEUED + 2)
        .take_while(|_| views.send(stuck, keys(b"x")).is_ok())
        .count();
    assert!(sent <= QUEUED + 1, "never waits: {sent}");
    assert_eq!(ends.count(), 1, "closed");
    assert!(views.send(stuck, keys(b"x")).is_err());
}

#[test]
fn closing_every_stream_ends_them_and_names_their_owners() {
    let streams = Bridges::new(Code::Failed);
    let ends = Ends::default();
    let (got, _reads) = channel();
    let a = streams
        .add(
            "one",
            Box::new(Reads(got.clone())),
            None,
            ends.end(),
            WhenFull::Wait,
        )
        .unwrap();
    let b = streams
        .add("two", Box::new(Reads(got)), None, ends.end(), WhenFull::Close)
        .unwrap();
    let mut owners = streams.close_all();
    owners.sort();
    assert_eq!(owners, ["one", "two"]);
    assert_eq!(ends.count(), 2);
    assert!(streams.send(a, keys(b"x")).is_err());
    assert!(streams.send(b, keys(b"x")).is_err());
}

#[test]
fn a_page_reaches_only_the_streams_of_its_own_profile() {
    let streams = Bridges::new(Code::Failed);
    let ends = Ends::default();
    let (got, reads) = channel();
    let mine = streams
        .add(
            "one",
            Box::new(Reads(got.clone())),
            None,
            ends.end(),
            WhenFull::Wait,
        )
        .unwrap();
    let other = streams
        .add("two", Box::new(Reads(got)), None, ends.end(), WhenFull::Wait)
        .unwrap();
    assert!(
        streams.send_as("one", other, keys(b"x")).is_err(),
        "another's key"
    );
    streams.close_as("one", other);
    assert_eq!(ends.count(), 0, "another's stream stays");
    streams.send_as("one", mine, keys(b"ok")).unwrap();
    assert_eq!(reads.recv_timeout(Duration::from_secs(5)).unwrap(), b"ok");
    streams.close_owned("two");
    assert_eq!(ends.count(), 1);
    assert!(streams.send(other, keys(b"x")).is_err());
    assert!(streams.send(mine, keys(b"x")).is_ok());
}

#[test]
fn closing_by_owner_prefix_ends_only_matching_window_streams() {
    let streams = Bridges::new(Code::Failed);
    let ends = Ends::default();
    let (got, _) = channel();
    let main_a = streams
        .add(
            "main:a",
            Box::new(Reads(got.clone())),
            None,
            ends.end(),
            WhenFull::Wait,
        )
        .unwrap();
    let main_b = streams
        .add(
            "main:b",
            Box::new(Reads(got.clone())),
            None,
            ends.end(),
            WhenFull::Wait,
        )
        .unwrap();
    let standalone = streams
        .add(
            "browser-a:a",
            Box::new(Reads(got)),
            None,
            ends.end(),
            WhenFull::Wait,
        )
        .unwrap();
    streams.close_owned_prefix("main:");
    assert_eq!(ends.count(), 2);
    assert!(streams.send(main_a, keys(b"x")).is_err());
    assert!(streams.send(main_b, keys(b"x")).is_err());
    assert!(streams.send(standalone, keys(b"ok")).is_ok());
}

#[test]
fn tracked_streams_close_by_owner_prefix_and_all() {
    let streams = Bridges::new(Code::Failed);
    let ends = Ends::default();
    let ws_main = streams.track("main:work", ends.end());
    let ws_standalone = streams.track("browser-work:work", ends.end());
    let ws_other = streams.track("browser-home:home", ends.end());
    assert!(streams.send(ws_main, keys(b"x")).is_err());

    streams.close_owned_prefix("main:");
    assert_eq!(ends.count(), 1);
    streams.close_owned("browser-work:work");
    assert_eq!(ends.count(), 2);
    assert_eq!(streams.close_all(), ["browser-home:home"]);
    assert_eq!(ends.count(), 3);
    streams.forget(ws_standalone);
    streams.forget(ws_other);
}

#[test]
fn the_pump_passes_chunks_and_stops_when_the_page_is_gone() {
    let mut seen = Vec::new();
    let gone = pump(&b"abcdef"[..], 4, |s| {
        seen.push(encode(s));
        true
    });
    assert!(!gone);
    assert_eq!(seen, ["YWJjZA==", "ZWY="]);
    assert!(pump(&b"abc"[..], 4, |_| false));
}

#[test]
fn small_reads_that_pile_up_go_on_as_one() {
    let (mut into, from) = std::os::unix::net::UnixStream::pair().unwrap();
    let mut seen = Vec::new();
    let page = std::thread::spawn(move || {
        pump_merged(from, 8, |s| {
            seen.push(s.to_vec());
            true
        });
        seen
    });
    // Written before the page takes any: merged, up to the chunk.
    for b in [b"ab", b"cd", b"ef", b"gh", b"ij"] {
        into.write_all(b).unwrap();
    }
    drop(into);
    let seen = page.join().unwrap();
    assert_eq!(seen.concat(), b"abcdefghij", "in order, nothing lost");
    assert!(
        seen.iter().all(|s| s.len() < 2 * 8),
        "about a chunk at most: {seen:?}"
    );
}
