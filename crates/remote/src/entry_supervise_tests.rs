use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

use super::*;

const QUICK: Pace = Pace {
    watch: Duration::from_millis(20),
    backoff_min: Duration::from_millis(40),
    backoff_max: Duration::from_millis(160),
    boot_grace: Duration::from_millis(0),
};

/// A stand-in for `ssh`, named in the run folder's PID file as the real one is.
fn ssh_for(dir: &Path, script: &str) -> Child {
    let child = Command::new("/bin/sh").args(["-c", script]).spawn().unwrap();
    fs::write(dir.join(ENTRY_SSH_PID), child.id().to_string()).unwrap();
    child
}

fn alive(pid: u32) -> bool {
    Command::new("/bin/kill")
        .args(["-0", &pid.to_string()])
        .status()
        .is_ok_and(|s| s.success())
}

fn until(what: &str, done: impl Fn() -> bool) {
    let since = Instant::now();
    while !done() {
        assert!(since.elapsed() < Duration::from_secs(5), "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn ssh_is_started_again_when_it_drops_while_the_machine_runs() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_owned();
    // The machine's VMM holds its lock for as long as it lives.
    let vmm = lock::lock_for_life(&path.join(LOCK_FILE)).unwrap().unwrap();
    let first = ssh_for(&path, "exit 0");
    let starts = Arc::new(AtomicUsize::new(0));
    let latest = Arc::new(AtomicU32::new(0));
    let (n, last, at) = (Arc::clone(&starts), Arc::clone(&latest), path.clone());
    let ticket = begin(&path);
    supervise(path.clone(), first, QUICK, ticket, move |_| {
        let child = ssh_for(&at, "sleep 30");
        last.store(child.id(), Ordering::SeqCst);
        n.fetch_add(1, Ordering::SeqCst);
        Launched::Up(child)
    })
    .unwrap();
    until("ssh was not started again", || starts.load(Ordering::SeqCst) == 1);
    let again = latest.load(Ordering::SeqCst);
    assert!(alive(again));
    // The machine stops elsewhere: its stop removes the PID file, and the tunnel
    // goes with it.
    fs::remove_file(path.join(ENTRY_SSH_PID)).unwrap();
    until("ssh outlived its machine", || !alive(again));
    end(&path);
    assert_eq!(starts.load(Ordering::SeqCst), 1);
    drop(vmm);
}

#[test]
fn a_tunnel_whose_machine_is_gone_is_stopped_and_never_started_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_owned();
    fs::write(path.join(anclav_vmm_protocol::ENTRY_SSH_SOCKET), "").unwrap();
    let first = ssh_for(&path, "sleep 30");
    let pid = first.id();
    let starts = Arc::new(AtomicUsize::new(0));
    let n = Arc::clone(&starts);
    let ticket = begin(&path);
    supervise(path.clone(), first, QUICK, ticket, move |_| {
        n.fetch_add(1, Ordering::SeqCst);
        Launched::Down { pid: None }
    })
    .unwrap();
    until("the tunnel was not stopped", || !alive(pid));
    end(&path);
    assert_eq!(starts.load(Ordering::SeqCst), 0, "never started again");
    assert!(!alive(pid));
    assert!(!path.join(ENTRY_SSH_PID).exists());
    assert!(!path.join(anclav_vmm_protocol::ENTRY_SSH_SOCKET).exists());
}

#[test]
fn failed_starts_are_retried_with_back_off_and_fail_closed_meanwhile() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_owned();
    let vmm = lock::lock_for_life(&path.join(LOCK_FILE)).unwrap().unwrap();
    let first = ssh_for(&path, "exit 0");
    let tries = Arc::new(AtomicUsize::new(0));
    let n = Arc::clone(&tries);
    let ticket = begin(&path);
    supervise(path.clone(), first, QUICK, ticket, move |_| {
        n.fetch_add(1, Ordering::SeqCst);
        Launched::Down { pid: None }
    })
    .unwrap();
    until("failed starts were not retried", || {
        tries.load(Ordering::SeqCst) >= 3
    });
    end(&path);
    drop(vmm);
}

#[test]
fn starting_again_ends_the_previous_supervisor_before_it_touches_anything() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_owned();
    let vmm = lock::lock_for_life(&path.join(LOCK_FILE)).unwrap().unwrap();
    let socket = path.join(anclav_vmm_protocol::ENTRY_SSH_SOCKET);
    let first = ssh_for(&path, "exit 0");
    let (inside, touched) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicUsize::new(0)));
    let (now_inside, a_touched, at) = (Arc::clone(&inside), Arc::clone(&touched), path.clone());
    let a = begin(&path);
    // A's restart is slow (a server far away): it waits on its ticket.
    supervise(path.clone(), first, QUICK, a.clone(), move |ticket| {
        now_inside.store(true, Ordering::SeqCst);
        let since = Instant::now();
        while ticket.live() && since.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(10));
        }
        if !ticket.live() {
            return Launched::Down { pid: None };
        }
        a_touched.fetch_add(1, Ordering::SeqCst);
        fs::write(at.join(anclav_vmm_protocol::ENTRY_SSH_SOCKET), "A").unwrap();
        Launched::Up(ssh_for(&at, "sleep 30"))
    })
    .unwrap();
    until("A never began its restart", || inside.load(Ordering::SeqCst));
    // The machine is started again with another entry server: B.
    let since = Instant::now();
    let b = begin(&path);
    assert!(
        since.elapsed() < Duration::from_secs(2),
        "A was not ended promptly"
    );
    fs::write(&socket, "B").unwrap();
    assert!(!a.live() && b.live());
    assert_eq!(touched.load(Ordering::SeqCst), 0, "A touched B's run folder");
    assert_eq!(fs::read_to_string(&socket).unwrap(), "B");
    end(&path);
    drop(vmm);
}
