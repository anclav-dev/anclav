//! The sync stream between the host's engine and the guest's server.
//!
//! The host connects (one stream per project, plus one for change notices), says
//! [`Request::Hello`] and then asks; the guest answers each request in order, so the
//! host may send many before reading the answers. Frames are a 4-byte big-endian
//! length, a tag and the payload: a JSON message, a chunk of a file's content, or
//! the end of a file's content (whether it was read whole and unchanged).

use std::io::{self, Read, Write};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::tree::{Entry, Hash, Tree};

/// Guest vsock port of the sync server.
pub const SYNC_PORT: u32 = 7001;
/// Bumped on any incompatible change to the messages below.
pub const PROTOCOL: u32 = 1;
/// A file's content travels in chunks of this size.
pub const CHUNK: usize = 256 * 1024;
/// Largest frame either side accepts: a tree of a few hundred thousand files.
const MAX_FRAME: usize = 64 * 1024 * 1024;

const TAG_MESSAGE: u8 = 0;
const TAG_CHUNK: u8 = 1;
const TAG_END: u8 = 2;

/// What the host asks. `expect` is the entry the asking side saw at the path in the
/// other side's last scan (`None`: nothing there): a change since then refuses the
/// request rather than overwrite it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Request {
    /// `project`: the folder's name under the guest user's `~/work`. A stream with
    /// `watch` only carries [`Reply::Changed`] notices from then on.
    Hello {
        protocol: u32,
        project: String,
        ignore: Vec<String>,
        watch: bool,
    },
    /// Scan again; only `paths` (from the guest's own watch) when given.
    Scan {
        #[serde(default)]
        paths: Option<Vec<String>>,
    },
    /// Answered with [`Reply::Data`] and the content.
    Get {
        path: String,
        expect: Option<Entry>,
    },
    /// Followed by the content.
    Put {
        path: String,
        exec: bool,
        mtime_ns: i64,
        expect: Option<Entry>,
    },
    /// Makes `path` from a file the guest already has with this content (a rename or
    /// a copy on the other side); refused when `from` no longer holds it.
    Copy {
        from: String,
        hash: Hash,
        path: String,
        exec: bool,
        mtime_ns: i64,
        expect: Option<Entry>,
    },
    Mkdir {
        path: String,
        expect: Option<Entry>,
    },
    Symlink {
        path: String,
        target: String,
        expect: Option<Entry>,
    },
    /// A directory goes with everything in it.
    Remove {
        path: String,
        expect: Option<Entry>,
    },
    /// `to` must not exist.
    Rename {
        from: String,
        to: String,
        expect: Option<Entry>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "re", rename_all = "snake_case")]
pub enum Reply {
    Hello {
        protocol: u32,
    },
    /// The whole tree (the stream's first scan).
    Tree {
        tree: Tree,
        errors: Vec<String>,
        /// Whether the scan failed to read anything beyond intentionally excluded links.
        #[serde(default)]
        unreadable: Option<bool>,
    },
    /// What changed since the previous scan on this stream: entries new or different,
    /// and paths gone.
    TreeChanges {
        changed: Tree,
        removed: Vec<String>,
        errors: Vec<String>,
        /// Whether the scan failed to read anything beyond intentionally excluded links.
        #[serde(default)]
        unreadable: Option<bool>,
    },
    /// Followed by the content.
    Data {
        exec: bool,
        mtime_ns: i64,
    },
    /// Done; `entry` is what is at the path now.
    Done {
        entry: Option<Entry>,
    },
    /// Not done, nothing changed: the path changed since the scan, or is not allowed.
    Refused {
        reason: String,
    },
    /// Something in the project changed (watch streams only): these paths, or
    /// (`None`) too much to list.
    Changed {
        #[serde(default)]
        paths: Option<Vec<String>>,
    },
    /// The stream cannot go on.
    Error {
        message: String,
    },
}

#[derive(Debug, Error)]
pub enum WireError {
    #[error("connection closed")]
    Closed,
    #[error("frame of {0} bytes is too large")]
    TooLarge(usize),
    #[error("unexpected frame")]
    Unexpected,
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("bad message: {0}")]
    Json(#[from] serde_json::Error),
}

fn write_frame(w: &mut impl Write, tag: u8, payload: &[u8]) -> io::Result<()> {
    let len = u32::try_from(payload.len()).map_err(|_| io::Error::other("frame too large"))?;
    let mut head = [0u8; 5];
    head[..4].copy_from_slice(&len.to_be_bytes());
    head[4] = tag;
    w.write_all(&head)?;
    w.write_all(payload)
}

fn read_frame(r: &mut impl Read) -> Result<(u8, Vec<u8>), WireError> {
    read_frame_capped(r, None)
}

fn read_frame_capped(r: &mut impl Read, max_chunk: Option<u64>) -> Result<(u8, Vec<u8>), WireError> {
    let mut head = [0u8; 5];
    if let Err(e) = r.read_exact(&mut head) {
        return Err(if e.kind() == io::ErrorKind::UnexpectedEof {
            WireError::Closed
        } else {
            e.into()
        });
    }
    let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
    let tag = head[4];
    if len > MAX_FRAME {
        return Err(WireError::TooLarge(len));
    }
    if tag == TAG_CHUNK && max_chunk.is_some_and(|cap| (len as u64) > cap) {
        return Err(WireError::TooLarge(len));
    }
    let mut payload = vec![0u8; len];
    r.read_exact(&mut payload)?;
    Ok((tag, payload))
}

/// Writes one message; the caller flushes when it waits for an answer.
pub fn send<T: Serialize>(w: &mut impl Write, msg: &T) -> Result<(), WireError> {
    write_frame(w, TAG_MESSAGE, &serde_json::to_vec(msg)?)?;
    Ok(())
}

pub fn recv<T: DeserializeOwned>(r: &mut impl Read) -> Result<T, WireError> {
    match read_frame(r)? {
        (TAG_MESSAGE, payload) => Ok(serde_json::from_slice(&payload)?),
        _ => Err(WireError::Unexpected),
    }
}

/// Sends `content` in chunks, then the end; `whole` says whether the sender read
/// what it meant to (a file that changed while read is not).
pub fn send_content(
    w: &mut impl Write,
    content: &mut impl Read,
    whole: impl FnOnce() -> bool,
) -> io::Result<()> {
    let mut buf = vec![0u8; CHUNK];
    loop {
        let n = match content.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => {
                // The receiver drops what it got; the stream stays usable.
                return write_frame(w, TAG_END, &[0]);
            }
        };
        write_frame(w, TAG_CHUNK, &buf[..n])?;
    }
    write_frame(w, TAG_END, &[u8::from(whole())])
}

/// Receives content into `out`, immediately aborting with [`WireError::TooLarge`]
/// if more than `max_bytes` arrive; true when the sender read it whole.
pub fn recv_content(r: &mut impl Read, out: &mut impl Write, max_bytes: u64) -> Result<bool, WireError> {
    let mut total: u64 = 0;
    loop {
        let remaining = max_bytes.saturating_sub(total);
        match read_frame_capped(r, Some(remaining))? {
            (TAG_CHUNK, data) => {
                if data.is_empty() {
                    return Err(WireError::Unexpected);
                }
                total = total
                    .checked_add(data.len() as u64)
                    .ok_or(WireError::TooLarge(usize::MAX))?;
                if total > max_bytes {
                    return Err(WireError::TooLarge(usize::try_from(total).unwrap_or(usize::MAX)));
                }
                out.write_all(&data)?;
            }
            (TAG_END, flag) => return Ok(flag.first() == Some(&1)),
            _ => return Err(WireError::Unexpected),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_and_content_share_one_stream() {
        let mut buf = Vec::new();
        let put = Request::Put {
            path: "a/b.txt".into(),
            exec: false,
            mtime_ns: 5,
            expect: None,
        };
        send(&mut buf, &put).unwrap();
        let big = vec![7u8; CHUNK * 2 + 10];
        send_content(&mut buf, &mut big.as_slice(), || true).unwrap();
        send(&mut buf, &Reply::Changed { paths: None }).unwrap();
        let mut r = buf.as_slice();
        assert_eq!(recv::<Request>(&mut r).unwrap(), put);
        let mut got = Vec::new();
        assert!(recv_content(&mut r, &mut got, big.len() as u64).unwrap());
        assert_eq!(got, big);
        assert_eq!(recv::<Reply>(&mut r).unwrap(), Reply::Changed { paths: None });
        assert!(matches!(recv::<Reply>(&mut r), Err(WireError::Closed)));
    }

    #[test]
    fn a_huge_frame_is_refused_before_it_is_read() {
        let mut head = u32::MAX.to_be_bytes().to_vec();
        head.push(TAG_MESSAGE);
        assert!(matches!(
            recv::<Reply>(&mut head.as_slice()),
            Err(WireError::TooLarge(_))
        ));
    }

    #[test]
    fn recv_content_aborts_immediately_when_stream_exceeds_max_bytes() {
        let mut buf = Vec::new();
        let data = vec![b'a'; 64];
        send_content(&mut buf, &mut data.as_slice(), || true).unwrap();
        let mut out = Vec::new();
        assert!(matches!(
            recv_content(&mut buf.as_slice(), &mut out, 32),
            Err(WireError::TooLarge(_))
        ));
        assert!(out.is_empty(), "oversized chunk must be rejected before writing");

        // Multi-chunk stream that exceeds max_bytes on the second chunk.
        let mut multi = Vec::new();
        write_frame(&mut multi, TAG_CHUNK, &[1u8; 20]).unwrap();
        write_frame(&mut multi, TAG_CHUNK, &[2u8; 20]).unwrap();
        write_frame(&mut multi, TAG_END, &[1]).unwrap();
        let mut out2 = Vec::new();
        assert!(matches!(
            recv_content(&mut multi.as_slice(), &mut out2, 30),
            Err(WireError::TooLarge(_))
        ));
        assert_eq!(out2.len(), 20);
    }
}
