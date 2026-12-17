//! A machine's VMM that ends by itself (the guest powered off, so libkrun
//! `_exit`s it) leaves no tunnel, key or socket behind, whoever started it.
//! The test plays the VMM: it holds the run directory and the settler's pipe.

#![allow(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use anclav_vmm_protocol::{
    ENTRY_SSH_LOG, ENTRY_SSH_PID, ENTRY_SSH_SOCKET, HOST_BUILD_SOCKET, LOCK_FILE, PID_FILE, lock,
};

const EXIT_PID: &str = "ssh-exit.pid";
const EXIT_WORK: &str = "ssh-exit-4242-0-1";
/// Pids no process has: nothing is signalled, the files still go.
const NO_PROCESS: [&str; 2] = ["2147483000", "2147483001"];
/// The ended VMM's pid, as it told its settler: no process has it now.
const ENDED_VMM: &str = "2147483003";

fn running_machine(run: &Path) {
    fs::write(run.join(ENTRY_SSH_PID), NO_PROCESS[0]).unwrap();
    fs::write(run.join(ENTRY_SSH_SOCKET), "").unwrap();
    fs::write(run.join(ENTRY_SSH_LOG), "").unwrap();
    fs::write(run.join(EXIT_PID), NO_PROCESS[1]).unwrap();
    fs::create_dir(run.join(EXIT_WORK)).unwrap();
    fs::write(run.join(EXIT_WORK).join("id_key"), "a key").unwrap();
    fs::write(run.join(HOST_BUILD_SOCKET), "").unwrap();
}

fn left(run: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(run)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n != LOCK_FILE)
        .collect();
    names.sort();
    names
}

/// The settler as the VMM starts it, told this run's entry tunnel.
fn settler(run: &Path) -> Child {
    let mut vmm = Command::new(env!("CARGO_BIN_EXE_anclav-vmm"));
    // An installed VMM finds libkrun beside it; this build's is where it was linked from.
    if cfg!(target_os = "linux") {
        vmm.env("LD_LIBRARY_PATH", env!("ANCLAV_LIBKRUN_LINKED"));
    }
    vmm.arg("--settle")
        .arg(run)
        .arg(NO_PROCESS[0])
        .arg(ENDED_VMM)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

fn ended(mut child: Child) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while child.try_wait().unwrap().is_none() {
        assert!(Instant::now() < deadline, "the settler did not end");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_vmm_that_ends_by_itself_leaves_no_tunnel_key_or_socket_behind() {
    let run = tempfile::tempdir().unwrap();
    let vmm = lock::try_lock(&run.path().join(LOCK_FILE)).unwrap().unwrap();
    running_machine(run.path());
    let mut settler = settler(run.path());
    // The VMM ends: its lock and its end of the pipe go with it.
    drop(vmm);
    drop(settler.stdin.take());
    ended(settler);
    assert_eq!(left(run.path()), Vec::<String>::new());
}

#[test]
fn a_machine_started_again_meanwhile_keeps_its_own_tunnels() {
    let run = tempfile::tempdir().unwrap();
    let vmm = lock::try_lock(&run.path().join(LOCK_FILE)).unwrap().unwrap();
    running_machine(run.path());
    let mut settler = settler(run.path());
    drop(vmm);
    // A new VMM holds the run directory before the settler looks, its pid written.
    let _next = lock::lock_for_life(&run.path().join(LOCK_FILE)).unwrap().unwrap();
    fs::write(run.path().join(PID_FILE), std::process::id().to_string()).unwrap();
    drop(settler.stdin.take());
    ended(settler);
    assert_eq!(left(run.path()).len(), 7, "{:?}", left(run.path()));
}

#[test]
fn a_status_check_holding_the_lock_as_the_vmm_ends_does_not_skip_the_cleanup() {
    let run = tempfile::tempdir().unwrap();
    let lock_file = run.path().join(LOCK_FILE);
    let vmm = lock::try_lock(&lock_file).unwrap().unwrap();
    running_machine(run.path());
    fs::write(run.path().join(PID_FILE), ENDED_VMM).unwrap();
    let mut settler = settler(run.path());
    drop(vmm);
    // The app's row refresh reads the machine's status just then (`is_held`).
    let checker = lock::FileLock::try_shared(fs::File::open(&lock_file).unwrap())
        .unwrap()
        .expect("the VMM's lock is let go at once");
    drop(settler.stdin.take());
    std::thread::sleep(Duration::from_millis(300));
    drop(checker);
    ended(settler);
    assert_eq!(left(run.path()), vec![PID_FILE.to_owned()]);
}

#[test]
fn an_entry_tunnel_of_a_start_underway_is_not_the_settlers() {
    let run = tempfile::tempdir().unwrap();
    let vmm = lock::try_lock(&run.path().join(LOCK_FILE)).unwrap().unwrap();
    running_machine(run.path());
    let mut settler = settler(run.path());
    drop(vmm);
    // The next start's own entry tunnel, up before its VMM.
    fs::write(run.path().join(ENTRY_SSH_PID), "2147483002").unwrap();
    drop(settler.stdin.take());
    ended(settler);
    assert_eq!(
        left(run.path()),
        vec![
            ENTRY_SSH_LOG.to_owned(),
            ENTRY_SSH_PID.to_owned(),
            ENTRY_SSH_SOCKET.to_owned()
        ]
    );
}
