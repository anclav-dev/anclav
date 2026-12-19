//! Full-duplex `WebSocket` <-> `view.sock` relay with RFC 6455 Ping/Pong keepalive.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use super::LeaseStart;
use super::frame::{read_ws_frame, write_ws_frame};

const READ_CHUNK: usize = 64 * 1024;
/// Periodic WebSocket Ping interval to detect half-open sockets after sleep/network changes.
const WS_PING_INTERVAL: Duration = Duration::from_secs(15);
/// Maximum time without any inbound WebSocket frame (including Pong) before closing.
const WS_PONG_TIMEOUT: Duration = Duration::from_secs(30);
/// Write timeout on loopback WebSocket sends so a stalled peer cannot wedge the pinger.
const WS_WRITE_TIMEOUT: Duration = Duration::from_secs(10);

/// Relays the switched connection and the screen's socket until either ends.
pub(super) fn bridge(
    tcp: TcpStream,
    unix: UnixStream,
    cancelled: &Arc<AtomicBool>,
    lease_start: Option<LeaseStart>,
) -> io::Result<()> {
    bridge_with_keepalive(
        tcp,
        unix,
        cancelled,
        lease_start,
        WS_PING_INTERVAL,
        WS_PONG_TIMEOUT,
    )
}

fn bridge_with_keepalive(
    tcp: TcpStream,
    unix: UnixStream,
    cancelled: &Arc<AtomicBool>,
    lease_start: Option<LeaseStart>,
    ping_interval: Duration,
    pong_timeout: Duration,
) -> io::Result<()> {
    let _lease = lease_start.map(|start| start());

    tcp.set_read_timeout(None)?;
    tcp.set_write_timeout(Some(WS_WRITE_TIMEOUT))?;

    let mut tcp_reader = tcp.try_clone()?;
    let tcp_writer = Arc::new(Mutex::new(tcp));
    let mut unix_reader = unix.try_clone()?;
    let unix_for_ping = unix.try_clone()?;
    let mut unix_writer = unix;
    let last_rx = Arc::new(Mutex::new(Instant::now()));
    let done = Arc::new((Mutex::new(false), Condvar::new()));

    let writer_for_unix = Arc::clone(&tcp_writer);
    let cancel_for_unix = Arc::clone(cancelled);
    let unix_to_ws = thread::spawn(move || {
        let mut buf = vec![0u8; READ_CHUNK];
        while !cancel_for_unix.load(Ordering::Acquire) {
            let Ok(n) = unix_reader.read(&mut buf) else { break };
            if n == 0 || cancel_for_unix.load(Ordering::Acquire) {
                break;
            }
            let Ok(mut w) = writer_for_unix.lock() else { break };
            if write_ws_frame(&mut w, 0x2, &buf[..n]).is_err() {
                break;
            }
        }
        if let Ok(mut w) = writer_for_unix.lock() {
            let _ = write_ws_frame(&mut w, 0x8, &[]);
            let _ = w.shutdown(Shutdown::Both);
        }
    });

    // Thread C: Periodic WebSocket Ping with Pong timeout to reap half-open sockets.
    let writer_for_ping = Arc::clone(&tcp_writer);
    let cancel_for_ping = Arc::clone(cancelled);
    let last_rx_ping = Arc::clone(&last_rx);
    let done_ping = Arc::clone(&done);
    let pinger = thread::spawn(move || {
        loop {
            let finished = done_ping.0.lock().unwrap_or_else(PoisonError::into_inner);
            let (guard, _) = done_ping
                .1
                .wait_timeout_while(finished, ping_interval, |f| !*f)
                .unwrap_or_else(PoisonError::into_inner);
            if *guard || cancel_for_ping.load(Ordering::Acquire) {
                break;
            }
            drop(guard);
            let silent = last_rx_ping
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .elapsed();
            let timed_out = silent >= pong_timeout;
            let ping_failed = !timed_out
                && writer_for_ping
                    .lock()
                    .map_or(true, |mut w| write_ws_frame(&mut w, 0x9, b"anclav").is_err());
            if timed_out || ping_failed {
                if timed_out {
                    cancel_for_ping.store(true, Ordering::Release);
                }
                let _ = unix_for_ping.shutdown(Shutdown::Both);
                if let Ok(w) = writer_for_ping.lock() {
                    let _ = w.shutdown(Shutdown::Both);
                }
                break;
            }
        }
    });

    // Thread B (current): WebSocket frames -> Unix (Xvnc).
    let mut payload = Vec::new();
    while !cancelled.load(Ordering::Acquire)
        && let Ok(Some((opcode, data))) = read_ws_frame(&mut tcp_reader, &mut payload)
    {
        *last_rx.lock().unwrap_or_else(PoisonError::into_inner) = Instant::now();
        match opcode {
            0x0 | 0x2 if unix_writer.write_all(data).is_err() => break,
            0x0 | 0x2 | 0xA => {}
            0x9 => {
                if tcp_writer
                    .lock()
                    .map_or(true, |mut w| write_ws_frame(&mut w, 0xA, data).is_err())
                {
                    break;
                }
            }
            _ => break,
        }
    }
    *done.0.lock().unwrap_or_else(PoisonError::into_inner) = true;
    done.1.notify_all();
    let _ = unix_writer.shutdown(Shutdown::Both);
    if let Ok(w) = tcp_writer.lock() {
        let _ = w.shutdown(Shutdown::Both);
    }
    let _ = pinger.join();
    let _ = unix_to_ws.join();
    Ok(())
}

#[cfg(test)]
#[path = "browser_ws_keepalive_tests.rs"]
mod keepalive_tests;
