//! Unit and regression tests for the loopback VNC `WebSocket` bridge (`browser_ws.rs`).

use std::io::{Read, Write};
use std::net::TcpStream;
use std::os::unix::net::UnixListener;
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use super::{compute_accept_key, read_ws_frame, spawn_view_ws};

fn ws_handshake(ws_url: &str) -> (TcpStream, String) {
    let rest = ws_url.strip_prefix("ws://").unwrap();
    let (addr, token) = rest.split_once('/').unwrap();
    let mut client = TcpStream::connect(addr).unwrap();
    let client_key = STANDARD.encode(b"the sample nonce");
    let req = format!(
        "GET /{token} HTTP/1.1\r\nHost: {addr}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {client_key}\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Protocol: binary\r\n\r\n"
    );
    client.write_all(req.as_bytes()).unwrap();
    let mut reply_buf = [0u8; 256];
    let n = client.read(&mut reply_buf).unwrap();
    let reply = std::str::from_utf8(&reply_buf[..n]).unwrap().to_owned();
    (client, reply)
}

#[test]
fn valid_token_relays_binary_and_wrong_token_gets_403() {
    let dir = tempfile::tempdir().unwrap();
    let sock_path = dir.path().join("view.sock");
    let u_listener = UnixListener::bind(&sock_path).unwrap();

    let server = thread::spawn(move || {
        let (mut s, _) = u_listener.accept().unwrap();
        let mut buf = [0u8; 4];
        s.read_exact(&mut buf).unwrap();
        assert_eq!(&buf, b"PING");
        s.write_all(b"PONG").unwrap();
    });

    let (ws_url, _handle) = spawn_view_ws(&sock_path).unwrap();
    let (mut client, resp_str) = ws_handshake(&ws_url);
    let expected_accept = compute_accept_key(&STANDARD.encode(b"the sample nonce"));
    assert!(resp_str.contains("101 Switching Protocols"), "{resp_str}");
    assert!(resp_str.contains(&expected_accept), "{resp_str}");
    assert!(resp_str.contains("Sec-WebSocket-Protocol: binary"), "{resp_str}");

    // Send masked binary frame "PING"
    let mask = [0x12, 0x34, 0x56, 0x78];
    let mut frame = vec![0x82, 0x84, mask[0], mask[1], mask[2], mask[3]];
    for (i, b) in b"PING".iter().enumerate() {
        frame.push(b ^ mask[i]);
    }
    client.write_all(&frame).unwrap();
    let mut out = Vec::new();
    let (op, data) = read_ws_frame(&mut client, &mut out).unwrap().unwrap();
    assert_eq!(op, 0x2);
    assert_eq!(data, b"PONG");
    server.join().unwrap();

    // Wrong token gets 403 Forbidden.
    let sock2 = dir.path().join("view2.sock");
    let _u2 = UnixListener::bind(&sock2).unwrap();
    let (ws_url2, _handle2) = spawn_view_ws(&sock2).unwrap();
    let addr2 = ws_url2.strip_prefix("ws://").unwrap().split_once('/').unwrap().0;
    let mut bad = TcpStream::connect(addr2).unwrap();
    bad.write_all(b"GET /wrong-token HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
        .unwrap();
    let mut resp2 = [0u8; 128];
    let n2 = bad.read(&mut resp2).unwrap();
    assert!(
        std::str::from_utf8(&resp2[..n2])
            .unwrap()
            .contains("403 Forbidden")
    );
}

#[test]
fn closing_handle_terminates_waiting_listener_promptly() {
    let dir = tempfile::tempdir().unwrap();
    let sock_path = dir.path().join("view-wait.sock");
    let u_listener = UnixListener::bind(&sock_path).unwrap();

    let (ws_url, handle) = spawn_view_ws(&sock_path).unwrap();
    let (mut unix_peer, _) = u_listener.accept().unwrap();
    unix_peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();

    let addr = ws_url
        .strip_prefix("ws://")
        .unwrap()
        .split_once('/')
        .unwrap()
        .0
        .to_owned();

    let started = Instant::now();
    handle.close();

    // Guest unix stream receives EOF promptly instead of waiting 10s for ACCEPT_TIMEOUT.
    let mut buf = [0u8; 16];
    let n = unix_peer.read(&mut buf).unwrap();
    assert_eq!(n, 0, "expected unix peer EOF on cancel");
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "cancel took too long: {:?}",
        started.elapsed()
    );

    // Loopback listener exits and stops accepting new connections shortly after cancel.
    let deadline = Instant::now() + Duration::from_secs(1);
    let mut closed = false;
    while Instant::now() < deadline {
        if TcpStream::connect(&addr).is_err() {
            closed = true;
            break;
        }
        thread::sleep(Duration::from_millis(15));
    }
    assert!(
        closed,
        "listener at {addr} was still accepting after handle.close()"
    );
}

#[test]
fn closing_handle_severs_active_ws_bridge_promptly() {
    let dir = tempfile::tempdir().unwrap();
    let sock_path = dir.path().join("view-active.sock");
    let u_listener = UnixListener::bind(&sock_path).unwrap();

    let (ws_url, handle) = spawn_view_ws(&sock_path).unwrap();
    let (mut unix_peer, _) = u_listener.accept().unwrap();
    unix_peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();

    let (mut client, resp) = ws_handshake(&ws_url);
    assert!(resp.contains("101 Switching Protocols"), "{resp}");
    client.set_read_timeout(Some(Duration::from_secs(2))).unwrap();

    let started = Instant::now();
    handle.close();

    // Both guest UnixStream and WebSocket TcpStream must see EOF/close promptly.
    let mut unix_buf = [0u8; 16];
    let u_read = unix_peer.read(&mut unix_buf);
    assert!(
        matches!(u_read, Ok(0) | Err(_)),
        "unix peer should close: {u_read:?}"
    );

    let mut tcp_buf = [0u8; 32];
    loop {
        match client.read(&mut tcp_buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => {} // optional WS Close frame before TCP FIN
        }
    }
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "active bridge teardown took too long: {:?}",
        started.elapsed()
    );
}

#[test]
fn strays_with_a_wrong_token_or_none_do_not_take_the_view_s_place() {
    let dir = tempfile::tempdir().unwrap();
    let sock_path = dir.path().join("view-strays.sock");
    let u_listener = UnixListener::bind(&sock_path).unwrap();
    let server = thread::spawn(move || {
        let (mut s, _) = u_listener.accept().unwrap();
        s.write_all(b"RFB").unwrap();
        thread::sleep(Duration::from_millis(200));
    });

    let (ws_url, _handle) = spawn_view_ws(&sock_path).unwrap();
    let addr = ws_url
        .strip_prefix("ws://")
        .unwrap()
        .split_once('/')
        .unwrap()
        .0
        .to_owned();

    // A page probing loopback ports: a wrong path, then a connection that says nothing.
    let mut prober = TcpStream::connect(&addr).unwrap();
    prober
        .write_all(b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
        .unwrap();
    let mut reply = String::new();
    prober.read_to_string(&mut reply).unwrap();
    assert!(reply.contains("403 Forbidden"), "{reply}");
    drop(TcpStream::connect(&addr).unwrap());

    let (mut client, resp) = ws_handshake(&ws_url);
    assert!(resp.contains("101 Switching Protocols"), "{resp}");
    let mut out = Vec::new();
    let (op, data) = read_ws_frame(&mut client, &mut out).unwrap().unwrap();
    assert_eq!((op, data), (0x2, &b"RFB"[..]));
    server.join().unwrap();

    // Once the view is connected, the port is gone.
    assert!(TcpStream::connect(&addr).is_err());
}

#[test]
fn silent_and_trickling_strays_do_not_hold_up_the_view() {
    let dir = tempfile::tempdir().unwrap();
    let sock_path = dir.path().join("view-trickle.sock");
    let _u_listener = UnixListener::bind(&sock_path).unwrap();
    let (ws_url, _handle) = spawn_view_ws(&sock_path).unwrap();
    let addr = ws_url
        .strip_prefix("ws://")
        .unwrap()
        .split_once('/')
        .unwrap()
        .0
        .to_owned();

    // Another local account holds two connections open: one says nothing, one
    // sends a byte now and then and never ends its request.
    let _silent = TcpStream::connect(&addr).unwrap();
    let mut trickle = TcpStream::connect(&addr).unwrap();
    let trickler = thread::spawn(move || {
        for b in b"GET /xxxxxxxxxxxx" {
            if trickle.write_all(&[*b]).is_err() {
                break;
            }
            thread::sleep(Duration::from_millis(300));
        }
    });

    let started = Instant::now();
    let (_client, resp) = ws_handshake(&ws_url);
    assert!(resp.contains("101 Switching Protocols"), "{resp}");
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "the view waited behind strays: {:?}",
        started.elapsed()
    );
    trickler.join().unwrap();
}
