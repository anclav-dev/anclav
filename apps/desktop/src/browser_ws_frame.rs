//! RFC 6455 loopback `WebSocket` handshake validation and binary frame codec
//! for `browser_ws.rs`.

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::time::Instant;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use sha1::{Digest, Sha1};

const WS_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
const MAX_HANDSHAKE_BYTES: usize = 8 * 1024;
const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;

/// The request's head, read by `deadline` as a whole: a peer that sends a
/// byte now and then gets no more time than a silent one.
pub(super) fn read_http_request(stream: &mut TcpStream, deadline: Instant) -> io::Result<String> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 512];
    while buf.len() < MAX_HANDSHAKE_BYTES {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        stream.set_read_timeout(Some(left))?;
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

pub(super) fn validate_handshake(req: &str, expected_token: &str) -> Option<(String, Option<&'static str>)> {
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

pub(super) fn compute_accept_key(key: &str) -> String {
    let mut hasher = Sha1::new();
    hasher.update(key.as_bytes());
    hasher.update(WS_GUID.as_bytes());
    STANDARD.encode(hasher.finalize())
}

pub(super) fn write_ws_frame(stream: &mut TcpStream, opcode: u8, data: &[u8]) -> io::Result<()> {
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

pub(super) fn read_ws_frame<'a>(
    stream: &mut TcpStream,
    buf: &'a mut Vec<u8>,
) -> io::Result<Option<(u8, &'a [u8])>> {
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
