//! Ephemeral single-use loopback binary `WebSocket` bridge (`127.0.0.1:0`)
//! connecting `WebView`'s native `WebSocket` directly to `<run_dir>/view.sock`.
//!
//! Eliminates base64 encoding, JSON serialization, and Tauri IPC per VNC frame
//! on both macOS (`WKWebView`) and Linux (`WebKitGTK`). Security properties:
//! - Loopback-only (`127.0.0.1:0`, random ephemeral port).
//! - Single-use 256-bit random path token verified in constant time.
//! - Listener closes immediately upon first accepted connection (or 10s timeout).
//! - `TCP_NODELAY` enabled for instant pointer/scroll/keyboard delivery.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use rand::RngCore;
use sha1::{Digest, Sha1};

const WS_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
const ACCEPT_TIMEOUT: Duration = Duration::from_secs(10);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_HANDSHAKE_BYTES: usize = 8 * 1024;
const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;
const READ_CHUNK: usize = 64 * 1024;

/// Opens a single-use binary `WebSocket` endpoint bridged to `view_socket`.
/// Connects to `view_socket` eagerly so callers fail fast if the screen isn't ready.
pub fn spawn_view_ws(view_socket: &Path) -> io::Result<String> {
    let unix = UnixStream::connect(view_socket)?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    listener.set_nonblocking(true)?;

    let mut raw = [0u8; 32];
    rand::rng().fill_bytes(&mut raw);
    let mut token = String::with_capacity(64);
    for b in raw {
        use std::fmt::Write as _;
        let _ = write!(&mut token, "{b:02x}");
    }
    let url = format!("ws://127.0.0.1:{port}/{token}");

    thread::spawn(move || {
        let Some(tcp) = accept_single(listener) else {
            return;
        };
        let _ = serve_ws(tcp, unix, &token);
    });
    Ok(url)
}

fn accept_single(listener: TcpListener) -> Option<TcpStream> {
    let deadline = Instant::now() + ACCEPT_TIMEOUT;
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                drop(listener);
                return Some(stream);
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    return None;
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(_) => return None,
        }
    }
}

fn serve_ws(mut tcp: TcpStream, unix: UnixStream, expected_token: &str) -> io::Result<()> {
    tcp.set_nonblocking(false)?;
    tcp.set_nodelay(true)?;
    tcp.set_read_timeout(Some(HANDSHAKE_TIMEOUT))?;
    tcp.set_write_timeout(Some(HANDSHAKE_TIMEOUT))?;

    let req = read_http_request(&mut tcp)?;
    let Some((key, subprotocol)) = validate_handshake(&req, expected_token) else {
        let _ = tcp.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        let _ = tcp.flush();
        return Ok(());
    };

    let accept = compute_accept_key(&key);
    let mut resp = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n"
    );
    if let Some(proto) = subprotocol {
        use std::fmt::Write as _;
        let _ = write!(&mut resp, "Sec-WebSocket-Protocol: {proto}\r\n");
    }
    resp.push_str("\r\n");
    tcp.write_all(resp.as_bytes())?;
    tcp.flush()?;

    tcp.set_read_timeout(None)?;
    tcp.set_write_timeout(None)?;

    let mut tcp_reader = tcp.try_clone()?;
    let tcp_writer = Arc::new(Mutex::new(tcp));
    let mut unix_reader = unix.try_clone()?;
    let mut unix_writer = unix;

    // Thread A: Unix (Xvnc) -> WebSocket binary frames.
    let writer_for_unix = Arc::clone(&tcp_writer);
    let unix_to_ws = thread::spawn(move || {
        let mut buf = vec![0u8; READ_CHUNK];
        loop {
            match unix_reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let Ok(mut w) = writer_for_unix.lock() else {
                        break;
                    };
                    if write_ws_frame(&mut w, 0x2, &buf[..n]).is_err() {
                        break;
                    }
                }
            }
        }
        if let Ok(mut w) = writer_for_unix.lock() {
            let _ = write_ws_frame(&mut w, 0x8, &[]);
            let _ = w.shutdown(Shutdown::Both);
        }
    });

    // Thread B (current): WebSocket frames -> Unix (Xvnc).
    let mut payload = Vec::new();
    while let Ok(Some((opcode, data))) = read_ws_frame(&mut tcp_reader, &mut payload) {
        match opcode {
            0x0 | 0x2 => {
                if unix_writer.write_all(data).is_err() {
                    break;
                }
            }
            0x9 => {
                if let Ok(mut w) = tcp_writer.lock()
                    && write_ws_frame(&mut w, 0xA, data).is_err()
                {
                    break;
                }
            }
            0xA => {}   // Pong
            _ => break, // Close or unsupported opcode
        }
    }
    let _ = unix_writer.shutdown(Shutdown::Both);
    if let Ok(w) = tcp_writer.lock() {
        let _ = w.shutdown(Shutdown::Both);
    }
    let _ = unix_to_ws.join();
    Ok(())
}

fn read_http_request(stream: &mut TcpStream) -> io::Result<String> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 512];
    while buf.len() < MAX_HANDSHAKE_BYTES {
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
    }
    String::from_utf8(buf).map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid utf-8"))
}

fn validate_handshake(req: &str, expected_token: &str) -> Option<(String, Option<&'static str>)> {
    let mut lines = req.split("\r\n");
    let first = lines.next()?;
    let mut parts = first.split_whitespace();
    if parts.next()? != "GET" {
        return None;
    }
    let path = parts.next()?.strip_prefix('/')?;
    if !const_time_eq(path.as_bytes(), expected_token.as_bytes()) {
        return None;
    }
    let mut ws_key = None;
    let mut has_binary_proto = false;
    for line in lines {
        if line.is_empty() {
            break;
        }
        if let Some((name, val)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("sec-websocket-key") {
                ws_key = Some(val.trim().to_owned());
            } else if name.eq_ignore_ascii_case("sec-websocket-protocol")
                && val.split(',').any(|p| p.trim().eq_ignore_ascii_case("binary"))
            {
                has_binary_proto = true;
            }
        }
    }
    Some((ws_key?, has_binary_proto.then_some("binary")))
}

fn const_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn compute_accept_key(key: &str) -> String {
    let mut hasher = Sha1::new();
    hasher.update(key.as_bytes());
    hasher.update(WS_GUID.as_bytes());
    STANDARD.encode(hasher.finalize())
}

fn write_ws_frame(stream: &mut TcpStream, opcode: u8, data: &[u8]) -> io::Result<()> {
    let mut hdr = [0u8; 10];
    hdr[0] = 0x80 | (opcode & 0x0f);
    let len = data.len();
    let hdr_len = if len <= 125 {
        hdr[1] = u8::try_from(len).unwrap_or(0);
        2
    } else if let Ok(len16) = u16::try_from(len) {
        hdr[1] = 126;
        hdr[2..4].copy_from_slice(&len16.to_be_bytes());
        4
    } else {
        hdr[1] = 127;
        let len64 = u64::try_from(len).unwrap_or(0).to_be_bytes();
        hdr[2..10].copy_from_slice(&len64);
        10
    };
    stream.write_all(&hdr[..hdr_len])?;
    if !data.is_empty() {
        stream.write_all(data)?;
    }
    stream.flush()
}

fn read_ws_frame<'a>(stream: &mut TcpStream, buf: &'a mut Vec<u8>) -> io::Result<Option<(u8, &'a [u8])>> {
    let mut hdr = [0u8; 2];
    if let Err(e) = stream.read_exact(&mut hdr) {
        return if e.kind() == io::ErrorKind::UnexpectedEof {
            Ok(None)
        } else {
            Err(e)
        };
    }
    let opcode = hdr[0] & 0x0f;
    let masked = (hdr[1] & 0x80) != 0;
    let mut len = usize::from(hdr[1] & 0x7f);
    if len == 126 {
        let mut ext = [0u8; 2];
        stream.read_exact(&mut ext)?;
        len = usize::from(u16::from_be_bytes(ext));
    } else if len == 127 {
        let mut ext = [0u8; 8];
        stream.read_exact(&mut ext)?;
        len = usize::try_from(u64::from_be_bytes(ext))
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "frame too large"))?;
    }
    if len > MAX_FRAME_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "frame exceeds limit"));
    }
    let mut mask = [0u8; 4];
    if masked {
        stream.read_exact(&mut mask)?;
    }
    buf.resize(len, 0);
    if len > 0 {
        stream.read_exact(buf)?;
        if masked {
            for (i, b) in buf.iter_mut().enumerate() {
                *b ^= mask[i & 3];
            }
        }
    }
    Ok(Some((opcode, buf.as_slice())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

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

        let ws_url = spawn_view_ws(&sock_path).unwrap();
        let rest = ws_url.strip_prefix("ws://").unwrap();
        let (addr, token) = rest.split_once('/').unwrap();
        let mut client = TcpStream::connect(addr).unwrap();
        let client_key = STANDARD.encode(b"the sample nonce");
        let expected_accept = compute_accept_key(&client_key);
        let req = format!(
            "GET /{token} HTTP/1.1\r\nHost: {addr}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {client_key}\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Protocol: binary\r\n\r\n"
        );
        client.write_all(req.as_bytes()).unwrap();
        let mut reply_buf = [0u8; 256];
        let n = client.read(&mut reply_buf).unwrap();
        let resp_str = std::str::from_utf8(&reply_buf[..n]).unwrap();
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
        let ws_url2 = spawn_view_ws(&sock2).unwrap();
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
}
