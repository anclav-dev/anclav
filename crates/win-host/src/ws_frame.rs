//! RFC 6455 loopback WebSocket handshake validation and async frame codec.

use std::io;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use sha1::{Digest, Sha1};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

const WS_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
const MAX_WS_FRAME: usize = 4 * 1024 * 1024;
const MAX_CONTROL_PAYLOAD: usize = 125;

pub(crate) fn validate_handshake(
    req: &str,
    expected_token: &str,
) -> Option<(String, Option<&'static str>)> {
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
    let mut has_upgrade_ws = false;
    let mut has_binary = false;
    for line in lines {
        if line.is_empty() {
            break;
        }
        if let Some((name, val)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("sec-websocket-key") {
                let k = val.trim();
                if !k.is_empty() {
                    ws_key = Some(k.to_owned());
                }
            } else if name.eq_ignore_ascii_case("upgrade")
                && val.trim().eq_ignore_ascii_case("websocket")
            {
                has_upgrade_ws = true;
            } else if name.eq_ignore_ascii_case("sec-websocket-protocol")
                && val.split(',').any(|p| p.trim().eq_ignore_ascii_case("binary"))
            {
                has_binary = true;
            }
        }
    }
    if !has_upgrade_ws {
        return None;
    }
    Some((ws_key?, has_binary.then_some("binary")))
}

fn const_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= std::hint::black_box(x ^ y);
    }
    std::hint::black_box(diff) == 0
}

pub(crate) fn compute_accept_key(key: &str) -> String {
    let mut hasher = Sha1::new();
    hasher.update(key.as_bytes());
    hasher.update(WS_GUID.as_bytes());
    STANDARD.encode(hasher.finalize())
}

pub(crate) async fn write_ws_frame<W: AsyncWrite + Unpin>(
    wr: &mut W,
    opcode: u8,
    data: &[u8],
) -> io::Result<()> {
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
    wr.write_all(&hdr[..hdr_len]).await?;
    if !data.is_empty() {
        wr.write_all(data).await?;
    }
    wr.flush().await
}

pub(crate) async fn read_ws_frame<R: AsyncRead + Unpin>(
    rd: &mut R,
    buf: &mut Vec<u8>,
) -> io::Result<Option<(u8, usize)>> {
    let mut hdr = [0u8; 2];
    if let Err(e) = rd.read_exact(&mut hdr).await {
        return if e.kind() == io::ErrorKind::UnexpectedEof {
            Ok(None)
        } else {
            Err(e)
        };
    }
    let opcode = hdr[0] & 0x0f;
    let masked = (hdr[1] & 0x80) != 0;
    // RFC 6455 §5.1: client-to-server frames MUST be masked.
    if !masked {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unmasked client ws frame",
        ));
    }
    let len_code = hdr[1] & 0x7f;
    let len = match len_code {
        0..=125 => usize::from(len_code),
        126 => {
            let mut ext = [0u8; 2];
            rd.read_exact(&mut ext).await?;
            usize::from(u16::from_be_bytes(ext))
        }
        127 => {
            let mut ext = [0u8; 8];
            rd.read_exact(&mut ext).await?;
            usize::try_from(u64::from_be_bytes(ext))
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "ws frame too large"))?
        }
        _ => unreachable!(),
    };
    if opcode >= 0x8 && len > MAX_CONTROL_PAYLOAD {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "ws control frame exceeds 125 bytes",
        ));
    }
    if len > MAX_WS_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "ws frame exceeds limit",
        ));
    }
    let mut mask = [0u8; 4];
    rd.read_exact(&mut mask).await?;
    buf.resize(len, 0);
    if len > 0 {
        rd.read_exact(buf).await?;
        for (i, b) in buf.iter_mut().enumerate() {
            *b ^= mask[i & 3];
        }
    }
    Ok(Some((opcode, len)))
}
