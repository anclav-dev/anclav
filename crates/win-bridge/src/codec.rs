//! Length-prefixed binary framing over async `stdio` pipes.
//!
//! Wire layout per frame:
//! - `tag: u8` (1 byte)
//! - `stream_id: u32` (4 bytes, big-endian; 0 for control frames, >0 for stream frames)
//! - `len: u32` (4 bytes, big-endian; bounded by [`MAX_FRAME_BYTES`])
//! - `payload: [u8; len]`

use std::io;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use zeroize::Zeroizing;

use crate::MAX_FRAME_BYTES;
use crate::host_action::{HostActionReq, HostActionResp};
use crate::protocol::{
    Frame, HelloAck, HelloReq, ProjectDirty, RpcRequest, RpcResponse, StreamOpen, StreamOpened,
    VaultKeyMaterial,
};

const HEADER_LEN: usize = 9;
const MAX_VAULT_KEY_BYTES: usize = 1024;
const MAX_HOST_VERSION_BYTES: usize = 256;
const MAX_HELLO_BYTES: usize = 4 + 2 + MAX_HOST_VERSION_BYTES + 1 + 2 + MAX_VAULT_KEY_BYTES;

const TAG_HELLO: u8 = 1;
const TAG_HELLO_ACK: u8 = 2;
const TAG_RPC_REQUEST: u8 = 3;
const TAG_RPC_RESPONSE: u8 = 4;
const TAG_EVENT: u8 = 5;
const TAG_STREAM_OPEN: u8 = 6;
const TAG_STREAM_OPENED: u8 = 7;
const TAG_STREAM_DATA: u8 = 8;
const TAG_STREAM_CLOSE: u8 = 9;
const TAG_PROJECT_DIRTY: u8 = 10;
const TAG_PING: u8 = 11;
const TAG_PONG: u8 = 12;
const TAG_HOST_ACTION: u8 = 13;
const TAG_HOST_ACTION_RESULT: u8 = 14;
const TAG_STREAM_HALF_CLOSE: u8 = 15;

#[derive(Debug, Error)]
pub enum CodecError {
    #[error("i/o error: {0}")]
    Io(#[from] io::Error),
    #[error("frame payload {len} exceeds maximum {max} bytes")]
    FrameTooLarge { len: usize, max: usize },
    #[error("unknown frame tag: {0}")]
    UnknownTag(u8),
    #[error("malformed frame payload: {0}")]
    Malformed(String),
    #[error("json codec error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Serialize, Deserialize)]
struct EventWire {
    name: String,
    payload: serde_json::Value,
}

#[derive(Serialize, Deserialize)]
struct StreamCloseWire {
    reason: Option<String>,
}

/// Writes one [`Frame`] to `writer` and flushes it.
pub async fn write_frame<W: AsyncWrite + Unpin>(
    writer: &mut W,
    frame: &Frame,
) -> Result<(), CodecError> {
    match frame {
        Frame::Hello(req) => {
            let payload = encode_hello(req)?;
            write_raw(writer, TAG_HELLO, 0, payload.as_slice()).await
        }
        Frame::HelloAck(ack) => write_json(writer, TAG_HELLO_ACK, 0, ack).await,
        Frame::RpcRequest(req) => write_json(writer, TAG_RPC_REQUEST, 0, req).await,
        Frame::RpcResponse(resp) => write_json(writer, TAG_RPC_RESPONSE, 0, resp).await,
        Frame::Event { name, payload } => {
            let wire = EventWire {
                name: name.clone(),
                payload: payload.clone(),
            };
            write_json(writer, TAG_EVENT, 0, &wire).await
        }
        Frame::StreamOpen(open) => {
            require_nonzero_stream(open.stream_id)?;
            write_json(writer, TAG_STREAM_OPEN, open.stream_id, open).await
        }
        Frame::StreamOpened(opened) => {
            require_nonzero_stream(opened.stream_id)?;
            write_json(writer, TAG_STREAM_OPENED, opened.stream_id, opened).await
        }
        Frame::StreamData { stream_id, bytes } => {
            require_nonzero_stream(*stream_id)?;
            write_raw(writer, TAG_STREAM_DATA, *stream_id, bytes).await
        }
        Frame::StreamClose { stream_id, reason } => {
            require_nonzero_stream(*stream_id)?;
            let wire = StreamCloseWire {
                reason: reason.clone(),
            };
            write_json(writer, TAG_STREAM_CLOSE, *stream_id, &wire).await
        }
        Frame::StreamHalfClose { stream_id } => {
            require_nonzero_stream(*stream_id)?;
            write_raw(writer, TAG_STREAM_HALF_CLOSE, *stream_id, &[]).await
        }
        Frame::ProjectDirty(dirty) => write_json(writer, TAG_PROJECT_DIRTY, 0, dirty).await,
        Frame::HostAction(req) => {
            let bytes = Zeroizing::new(serde_json::to_vec(req)?);
            write_raw(writer, TAG_HOST_ACTION, 0, bytes.as_slice()).await
        }
        Frame::HostActionResult(resp) => write_json(writer, TAG_HOST_ACTION_RESULT, 0, resp).await,
        Frame::Ping(nonce) => write_raw(writer, TAG_PING, 0, &nonce.to_be_bytes()).await,
        Frame::Pong(nonce) => write_raw(writer, TAG_PONG, 0, &nonce.to_be_bytes()).await,
    }
}

/// Reads the next [`Frame`] from `reader`. Returns `Ok(None)` on clean EOF.
pub async fn read_frame<R: AsyncRead + Unpin>(reader: &mut R) -> Result<Option<Frame>, CodecError> {
    let mut header = [0u8; HEADER_LEN];
    let mut read = 0usize;
    while read < HEADER_LEN {
        let n = reader.read(&mut header[read..]).await?;
        if n == 0 {
            if read == 0 {
                return Ok(None);
            }
            return Err(CodecError::Io(io::Error::from(io::ErrorKind::UnexpectedEof)));
        }
        read += n;
    }

    let tag = header[0];
    let stream_id = u32::from_be_bytes([header[1], header[2], header[3], header[4]]);
    let len_u32 = u32::from_be_bytes([header[5], header[6], header[7], header[8]]);
    let len = usize::try_from(len_u32).map_err(|_| CodecError::FrameTooLarge {
        len: usize::MAX,
        max: MAX_FRAME_BYTES,
    })?;
    validate_header(tag, stream_id, len)?;

    if tag == TAG_HELLO {
        let mut buf = Zeroizing::new(vec![0u8; len]);
        reader.read_exact(buf.as_mut_slice()).await?;
        return Ok(Some(Frame::Hello(decode_hello(buf.as_slice())?)));
    }
    if tag == TAG_HOST_ACTION {
        let mut buf = Zeroizing::new(vec![0u8; len]);
        reader.read_exact(buf.as_mut_slice()).await?;
        return Ok(Some(Frame::HostAction(serde_json::from_slice::<HostActionReq>(
            buf.as_slice(),
        )?)));
    }

    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf).await?;

    let frame = match tag {
        TAG_HELLO_ACK => Frame::HelloAck(serde_json::from_slice::<HelloAck>(&buf)?),
        TAG_RPC_REQUEST => Frame::RpcRequest(serde_json::from_slice::<RpcRequest>(&buf)?),
        TAG_RPC_RESPONSE => Frame::RpcResponse(serde_json::from_slice::<RpcResponse>(&buf)?),
        TAG_EVENT => {
            let wire: EventWire = serde_json::from_slice(&buf)?;
            Frame::Event {
                name: wire.name,
                payload: wire.payload,
            }
        }
        TAG_STREAM_OPEN => {
            let open: StreamOpen = serde_json::from_slice(&buf)?;
            if open.stream_id != stream_id {
                return Err(CodecError::Malformed("stream_id mismatch in StreamOpen".into()));
            }
            Frame::StreamOpen(open)
        }
        TAG_STREAM_OPENED => {
            let opened: StreamOpened = serde_json::from_slice(&buf)?;
            if opened.stream_id != stream_id {
                return Err(CodecError::Malformed("stream_id mismatch in StreamOpened".into()));
            }
            Frame::StreamOpened(opened)
        }
        TAG_STREAM_DATA => Frame::StreamData {
            stream_id,
            bytes: buf,
        },
        TAG_STREAM_CLOSE => {
            let wire: StreamCloseWire = serde_json::from_slice(&buf)?;
            Frame::StreamClose {
                stream_id,
                reason: wire.reason,
            }
        }
        TAG_STREAM_HALF_CLOSE => Frame::StreamHalfClose { stream_id },
        TAG_PROJECT_DIRTY => Frame::ProjectDirty(serde_json::from_slice::<ProjectDirty>(&buf)?),
        TAG_HOST_ACTION_RESULT => {
            Frame::HostActionResult(serde_json::from_slice::<HostActionResp>(&buf)?)
        }
        TAG_PING => Frame::Ping(decode_nonce(&buf)?),
        TAG_PONG => Frame::Pong(decode_nonce(&buf)?),
        other => return Err(CodecError::UnknownTag(other)),
    };
    Ok(Some(frame))
}

fn require_nonzero_stream(stream_id: u32) -> Result<(), CodecError> {
    if stream_id == 0 {
        return Err(CodecError::Malformed("stream_id must be non-zero".into()));
    }
    Ok(())
}

/// Validates tag, `stream_id` polarity, and payload bounds before allocating.
fn validate_header(tag: u8, stream_id: u32, len: usize) -> Result<(), CodecError> {
    let max = match tag {
        TAG_HELLO => {
            if stream_id != 0 {
                return Err(CodecError::Malformed("control frame must use stream_id 0".into()));
            }
            MAX_HELLO_BYTES
        }
        TAG_PING | TAG_PONG => {
            if stream_id != 0 {
                return Err(CodecError::Malformed("control frame must use stream_id 0".into()));
            }
            if len != 8 {
                return Err(CodecError::Malformed(format!("expected 8-byte nonce, got {len}")));
            }
            8
        }
        TAG_HELLO_ACK
        | TAG_RPC_REQUEST
        | TAG_RPC_RESPONSE
        | TAG_EVENT
        | TAG_PROJECT_DIRTY
        | TAG_HOST_ACTION
        | TAG_HOST_ACTION_RESULT => {
            if stream_id != 0 {
                return Err(CodecError::Malformed("control frame must use stream_id 0".into()));
            }
            MAX_FRAME_BYTES
        }
        TAG_STREAM_OPEN | TAG_STREAM_OPENED | TAG_STREAM_DATA | TAG_STREAM_CLOSE => {
            require_nonzero_stream(stream_id)?;
            MAX_FRAME_BYTES
        }
        TAG_STREAM_HALF_CLOSE => {
            require_nonzero_stream(stream_id)?;
            if len != 0 {
                return Err(CodecError::Malformed(format!(
                    "expected empty StreamHalfClose payload, got {len}"
                )));
            }
            0
        }
        other => return Err(CodecError::UnknownTag(other)),
    };
    if len > max {
        return Err(CodecError::FrameTooLarge { len, max });
    }
    Ok(())
}

async fn write_json<W: AsyncWrite + Unpin, T: Serialize>(
    writer: &mut W,
    tag: u8,
    stream_id: u32,
    value: &T,
) -> Result<(), CodecError> {
    let bytes = serde_json::to_vec(value)?;
    write_raw(writer, tag, stream_id, &bytes).await
}

async fn write_raw<W: AsyncWrite + Unpin>(
    writer: &mut W,
    tag: u8,
    stream_id: u32,
    payload: &[u8],
) -> Result<(), CodecError> {
    if payload.len() > MAX_FRAME_BYTES {
        return Err(CodecError::FrameTooLarge {
            len: payload.len(),
            max: MAX_FRAME_BYTES,
        });
    }
    let len_u32 = u32::try_from(payload.len()).map_err(|_| CodecError::FrameTooLarge {
        len: payload.len(),
        max: MAX_FRAME_BYTES,
    })?;
    let mut header = [0u8; HEADER_LEN];
    header[0] = tag;
    header[1..5].copy_from_slice(&stream_id.to_be_bytes());
    header[5..9].copy_from_slice(&len_u32.to_be_bytes());
    writer.write_all(&header).await?;
    writer.write_all(payload).await?;
    writer.flush().await?;
    Ok(())
}

fn decode_nonce(buf: &[u8]) -> Result<u64, CodecError> {
    let bytes: [u8; 8] = buf
        .try_into()
        .map_err(|_| CodecError::Malformed(format!("expected 8-byte nonce, got {}", buf.len())))?;
    Ok(u64::from_be_bytes(bytes))
}

/// Binary encoding for `HelloReq` so key material never touches JSON buffers.
/// Format: `protocol(u32) | ver_len(u16) | ver_utf8 | has_key(u8) | [key_len(u16) | key_bytes]`.
fn encode_hello(req: &HelloReq) -> Result<Zeroizing<Vec<u8>>, CodecError> {
    let ver = req.host_version.as_bytes();
    if ver.len() > MAX_HOST_VERSION_BYTES {
        return Err(CodecError::Malformed("host_version exceeds limit".into()));
    }
    let ver_len = u16::try_from(ver.len())
        .map_err(|_| CodecError::Malformed("host_version exceeds u16".into()))?;
    let key_slice = req.vault_key.as_ref().map(VaultKeyMaterial::as_bytes);
    if let Some(k) = key_slice
        && k.len() > MAX_VAULT_KEY_BYTES
    {
        return Err(CodecError::Malformed("vault_key exceeds limit".into()));
    }

    let capacity = 4 + 2 + ver.len() + 1 + key_slice.map_or(0, |k| 2 + k.len());
    let mut out = Zeroizing::new(Vec::with_capacity(capacity));
    out.extend_from_slice(&req.protocol.to_be_bytes());
    out.extend_from_slice(&ver_len.to_be_bytes());
    out.extend_from_slice(ver);
    match key_slice {
        None => out.push(0),
        Some(k) => {
            let k_len = u16::try_from(k.len())
                .map_err(|_| CodecError::Malformed("vault_key exceeds u16".into()))?;
            out.push(1);
            out.extend_from_slice(&k_len.to_be_bytes());
            out.extend_from_slice(k);
        }
    }
    Ok(out)
}

fn decode_hello(buf: &[u8]) -> Result<HelloReq, CodecError> {
    if buf.len() < 7 {
        return Err(CodecError::Malformed("truncated Hello header".into()));
    }
    let protocol = u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]]);
    let ver_len = usize::from(u16::from_be_bytes([buf[4], buf[5]]));
    if ver_len > MAX_HOST_VERSION_BYTES || buf.len() < 6 + ver_len + 1 {
        return Err(CodecError::Malformed("invalid Hello host_version length".into()));
    }
    let host_version = std::str::from_utf8(&buf[6..6 + ver_len])
        .map_err(|_| CodecError::Malformed("non-UTF-8 host_version".into()))?
        .to_owned();
    let mut pos = 6 + ver_len;
    let has_key = buf[pos];
    pos += 1;
    let vault_key = match has_key {
        0 => {
            if pos != buf.len() {
                return Err(CodecError::Malformed("trailing bytes in Hello".into()));
            }
            None
        }
        1 => {
            if buf.len() < pos + 2 {
                return Err(CodecError::Malformed("truncated Hello vault_key length".into()));
            }
            let k_len = usize::from(u16::from_be_bytes([buf[pos], buf[pos + 1]]));
            pos += 2;
            if k_len > MAX_VAULT_KEY_BYTES || buf.len() != pos + k_len {
                return Err(CodecError::Malformed("invalid Hello vault_key length".into()));
            }
            Some(VaultKeyMaterial::new(buf[pos..pos + k_len].to_vec()))
        }
        other => return Err(CodecError::Malformed(format!("invalid Hello has_key flag: {other}"))),
    };
    Ok(HelloReq {
        protocol,
        host_version,
        vault_key,
    })
}
