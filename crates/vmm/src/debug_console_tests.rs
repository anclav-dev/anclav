use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

use anclav_vmm_protocol::{CONSOLE_LOG, DEBUG_CONSOLE_SOCKET};

use super::*;

fn read_until_contains(stream: &mut UnixStream, needle: &str, timeout: Duration) -> String {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(100)));
    let deadline = Instant::now() + timeout;
    let mut out = Vec::new();
    let mut buf = [0_u8; 1024];
    while Instant::now() < deadline {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                out.extend_from_slice(&buf[..n]);
                if String::from_utf8_lossy(&out).contains(needle) {
                    break;
                }
            }
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[test]
fn debug_console_is_strictly_gated_on_debug_assertions() {
    assert!(
        cfg!(debug_assertions),
        "debug_console module must only compile when debug_assertions is enabled"
    );
}

#[test]
fn socket_has_0600_mode_rejects_symlinks_and_cleans_up_on_drop() {
    let dir = tempfile::tempdir().unwrap();
    let run_dir = dir.path();
    let sock_path = run_dir.join(DEBUG_CONSOLE_SOCKET);

    // A symlink at console.sock must be refused.
    let target = run_dir.join("outside");
    fs::write(&target, b"keep").unwrap();
    std::os::unix::fs::symlink(&target, &sock_path).unwrap();
    let err = DebugConsole::start(run_dir, &run_dir.join(CONSOLE_LOG))
        .unwrap_err()
        .to_string();
    assert!(err.contains("symlink"), "{err}");
    assert_eq!(fs::read(&target).unwrap(), b"keep");
    fs::remove_file(&sock_path).unwrap();

    // Normal start creates 0o600 socket, removes staging dir, and cleans up on Drop.
    let console = DebugConsole::start(run_dir, &run_dir.join(CONSOLE_LOG)).unwrap();
    assert_eq!(console.socket_path(), sock_path);
    assert!(
        !run_dir.join(".c").exists(),
        "staging directory must be removed after atomic rename"
    );
    let mode = fs::symlink_metadata(&sock_path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, PRIVATE_SOCKET_MODE, "expected 0o600, got {mode:#o}");

    drop(console);
    assert!(!sock_path.exists(), "console.sock must be removed on Drop");
}

#[test]
fn streams_console_log_and_catches_up_late_clients_from_ring() {
    let dir = tempfile::tempdir().unwrap();
    let run_dir = dir.path();
    let log_path = run_dir.join(CONSOLE_LOG);

    let console = DebugConsole::start(run_dir, &run_dir.join(CONSOLE_LOG)).unwrap();

    // Write boot lines before any client connects.
    {
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
            .unwrap();
        writeln!(f, "[0.000] kernel boot").unwrap();
        f.flush().unwrap();
    }

    // Late client receives the ring snapshot and subsequent live lines.
    let mut client = UnixStream::connect(console.socket_path()).unwrap();
    let first = read_until_contains(&mut client, "kernel boot", Duration::from_secs(2));
    assert!(first.contains("[0.000] kernel boot"), "got: {first:?}");

    {
        let mut f = OpenOptions::new().append(true).open(&log_path).unwrap();
        writeln!(f, "[1.234] systemd ready").unwrap();
        f.flush().unwrap();
    }
    let second = read_until_contains(&mut client, "systemd ready", Duration::from_secs(2));
    assert!(second.contains("[1.234] systemd ready"), "got: {second:?}");
}

#[test]
fn tee_writes_to_both_log_and_connected_debug_client() {
    let dir = tempfile::tempdir().unwrap();
    let console = DebugConsole::start(dir.path(), &dir.path().join(CONSOLE_LOG)).unwrap();

    let mut client = UnixStream::connect(console.socket_path()).unwrap();
    // Ensure client subscription is registered before publishing.
    thread::sleep(Duration::from_millis(50));

    let input = b"line-one\nline-two\n";
    let mut reader = &input[..];
    let mut log_sink = Vec::new();
    tee_to_log_and_hub(&mut reader, &mut log_sink, console.hub()).unwrap();

    assert_eq!(log_sink, input);
    let received = read_until_contains(&mut client, "line-two", Duration::from_secs(2));
    assert_eq!(received, "line-one\nline-two\n");
}

#[test]
fn publishing_never_blocks_with_no_clients_or_stalled_client() {
    let dir = tempfile::tempdir().unwrap();
    let console = DebugConsole::start(dir.path(), &dir.path().join(CONSOLE_LOG)).unwrap();

    let big_chunk = vec![b'A'; 4096];

    // 1. No clients attached: 2 MiB publishes almost instantaneously.
    let start = Instant::now();
    for _ in 0..512 {
        console.hub().publish(&big_chunk);
    }
    assert!(
        start.elapsed() < Duration::from_secs(1),
        "publish blocked without clients: {:?}",
        start.elapsed()
    );

    // 2. Slow/stalled client connects and never reads: 4 MiB still never stalls publisher.
    let _stalled_client = UnixStream::connect(console.socket_path()).unwrap();
    thread::sleep(Duration::from_millis(50));

    let start_stalled = Instant::now();
    for _ in 0..1024 {
        console.hub().publish(&big_chunk);
    }
    assert!(
        start_stalled.elapsed() < Duration::from_secs(1),
        "publish stalled due to slow client: {:?}",
        start_stalled.elapsed()
    );

    // Ring buffer remains strictly bounded.
    let mut late = UnixStream::connect(console.socket_path()).unwrap();
    let _ = late.set_read_timeout(Some(Duration::from_millis(200)));
    let mut snapshot = Vec::new();
    let mut buf = [0_u8; 4096];
    while let Ok(n) = late.read(&mut buf) {
        if n == 0 {
            break;
        }
        snapshot.extend_from_slice(&buf[..n]);
    }
    assert!(
        snapshot.len() <= RING_CAPACITY_BYTES,
        "ring exceeded cap: {} > {}",
        snapshot.len(),
        RING_CAPACITY_BYTES
    );
}

#[test]
fn tailer_refuses_symlink_console_log_via_o_nofollow() {
    let dir = tempfile::tempdir().unwrap();
    let run_dir = dir.path();
    let secret = run_dir.join("host-secret.txt");
    fs::write(&secret, "TOP_SECRET_LINE\n").unwrap();
    std::os::unix::fs::symlink(&secret, run_dir.join(CONSOLE_LOG)).unwrap();

    let console = DebugConsole::start(run_dir, &run_dir.join(CONSOLE_LOG)).unwrap();
    thread::sleep(Duration::from_millis(100));

    let mut client = UnixStream::connect(console.socket_path()).unwrap();
    let received = read_until_contains(&mut client, "TOP_SECRET_LINE", Duration::from_millis(200));
    assert!(
        !received.contains("TOP_SECRET_LINE"),
        "symlink console.log must never be followed: {received:?}"
    );
}

#[test]
fn disconnected_clients_release_slots_during_quiet_console_periods() {
    let dir = tempfile::tempdir().unwrap();
    let console = DebugConsole::start(dir.path(), &dir.path().join(CONSOLE_LOG)).unwrap();

    // Saturate MAX_CLIENTS with zero console output, then disconnect all of them.
    {
        let mut clients = Vec::new();
        for _ in 0..MAX_CLIENTS {
            clients.push(UnixStream::connect(console.socket_path()).unwrap());
        }
        thread::sleep(Duration::from_millis(50));
    }

    // Still completely quiet (nothing published): wait for idle poll to release slots.
    thread::sleep(Duration::from_millis(450));

    let mut fresh = UnixStream::connect(console.socket_path()).unwrap();
    thread::sleep(Duration::from_millis(50));
    console.hub().publish(b"after-quiet-reconnect\n");
    let got = read_until_contains(&mut fresh, "after-quiet-reconnect", Duration::from_secs(2));
    assert!(
        got.contains("after-quiet-reconnect"),
        "fresh client was rejected because disconnected slots leaked: {got:?}"
    );
}
