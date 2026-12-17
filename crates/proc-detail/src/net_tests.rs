use std::cell::Cell;

use super::*;

fn sock(inode: u64, sent: u64) -> TcpSocket {
    TcpSocket {
        inode,
        sent,
        received: sent * 2,
        segs_out: 1,
        segs_in: 2,
    }
}

fn proc_(pid: u32) -> ProcRef {
    ProcRef { pid, started: 10 }
}

fn started(pid: u32, at: u64) -> ProcRef {
    ProcRef { pid, started: at }
}

#[test]
fn a_connection_counts_for_the_process_holding_it_and_stays_after_it_closes() {
    let mut net = NetTracker::default();
    let procs = [proc_(5), proc_(6), proc_(7)];
    let fds = |pid: u32| match pid {
        5 => Some(vec![100]),
        6 => Some(vec![101]),
        _ => Some(vec![]),
    };
    let t = net.update(&[sock(100, 10), sock(101, 3)], &procs, fds);
    assert_eq!(t[&(5, 10)].sent, 10);
    assert_eq!(t[&(6, 10)].sent, 3);
    assert_eq!(t[&(5, 10)].received, 20);

    let t = net.update(&[sock(100, 15)], &procs, fds);
    assert_eq!(t[&(5, 10)].sent, 15);
    assert_eq!(
        t[&(6, 10)].sent,
        3,
        "a connection closed while watched keeps counting"
    );
    assert_eq!(t[&(6, 10)].packets_in, 2);
}

#[test]
fn a_connection_handed_on_belongs_to_the_process_that_started_last() {
    // As socket activation: init (pid 1, root) accepted it, a session that
    // started later and changed its user holds it too.
    let mut net = NetTracker::default();
    let procs = [started(1, 1), started(438, 900), started(457, 950)];
    let fds = |pid: u32| Some(if pid == 457 || pid == 1 { vec![300] } else { vec![] });
    let t = net.update(&[sock(300, 7)], &procs, fds);
    assert!(!t.contains_key(&(1, 1)), "not init, which only passed it on");
    assert_eq!(t[&(457, 950)].sent, 7, "found though it changed its user");
}

#[test]
fn descriptors_are_looked_through_only_while_a_connection_is_young() {
    let mut net = NetTracker::default();
    let procs = [proc_(5), proc_(7)];
    let asked = Cell::new(0);
    let fds = |pid: u32| {
        asked.set(asked.get() + 1);
        Some(if pid == 5 { vec![100] } else { vec![] })
    };
    for sent in 1..=PROVISIONAL_READINGS {
        net.update(&[sock(100, u64::from(sent))], &procs, fds);
    }
    let looked = asked.get();
    assert_eq!(
        looked,
        2 * PROVISIONAL_READINGS,
        "every process, each young reading"
    );
    let t = net.update(&[sock(100, 9)], &procs, fds);
    assert_eq!(
        asked.get(),
        looked,
        "a settled connection is not looked for again"
    );
    assert_eq!(t[&(5, 10)].sent, 9);
    // A connection no readable process holds is not looked for every second.
    let mut net = NetTracker::default();
    for _ in 0..PROVISIONAL_READINGS {
        net.update(&[sock(200, 1)], &procs, |_| None);
    }
    let t = net.update(&[sock(200, 1)], &procs, |_| -> Option<Vec<u64>> {
        unreachable!()
    });
    assert!(t.is_empty());
}

#[test]
fn a_holder_that_comes_a_reading_later_still_gets_its_connection() {
    // The process was not in the list read before the connections.
    let mut net = NetTracker::default();
    let fds = |pid: u32| Some(if pid == 9 { vec![100] } else { vec![] });
    assert!(net.update(&[sock(100, 3)], &[proc_(1)], fds).is_empty());
    let t = net.update(&[sock(100, 5)], &[proc_(1), proc_(9)], fds);
    assert_eq!(t[&(9, 10)].sent, 5, "its whole traffic");
}

#[test]
fn a_worker_that_takes_over_after_the_accept_gets_the_connection_from_init() {
    let mut net = NetTracker::default();
    let first = |pid: u32| Some(if pid == 1 { vec![300] } else { vec![] });
    let t = net.update(&[sock(300, 2)], &[started(1, 1)], first);
    assert_eq!(t[&(1, 1)].sent, 2, "for now");
    let both = |pid: u32| Some(if pid == 1 || pid == 457 { vec![300] } else { vec![] });
    let t = net.update(&[sock(300, 8)], &[started(1, 1), started(457, 950)], both);
    assert!(!t.contains_key(&(1, 1)), "not init, which only handed it on");
    assert_eq!(t[&(457, 950)].sent, 8);
}

#[test]
fn a_process_that_ended_is_forgotten_and_its_connection_counted_for_the_next_from_then_on() {
    let mut net = NetTracker::default();
    let fds = |pid: u32| Some(if pid == 5 { vec![100] } else { vec![100, 101] });
    let t = net.update(&[sock(100, 4), sock(101, 1)], &[started(5, 20), proc_(6)], fds);
    assert_eq!(t[&(5, 20)].sent, 4, "the newer of the two holders");
    // 5 ended; 6 still holds the connection they shared.
    let t = net.update(&[sock(100, 9)], &[proc_(6)], fds);
    assert!(!t.contains_key(&(5, 20)));
    assert_eq!(
        t[&(6, 10)].sent,
        1 + (9 - 4),
        "101 closed, and 100 since 6 took it over"
    );
}
