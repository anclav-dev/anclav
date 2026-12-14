//! Length-prefixed JSON wire protocol for the host build bridge (`vsock:7003`, ADR 0030).
//!
//! Each message is framed as a 4-byte big-endian unsigned byte length followed
//! by that many UTF-8 JSON bytes. Both reader and writer enforce strict upper
//! bounds (`MAX_REQUEST_BYTES` / `MAX_RESPONSE_BYTES`) before allocating.

use std::io::{self, Read, Write};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Host-side vsock port serving the opt-in host build bridge (ADR 0030).
pub const HOST_BUILD_PORT: u32 = 7003;
/// Maximum encoded byte size of a guest-to-host build request frame (64 KiB).
pub const MAX_REQUEST_BYTES: usize = 64 * 1024;
/// Maximum encoded byte size of a host-to-guest build response frame (2 MiB).
pub const MAX_RESPONSE_BYTES: usize = 2 * 1024 * 1024;

const FRAME_LEN_BYTES: usize = 4;

/// Guest-to-host request to run one allowlisted build tool on a synced project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostBuildWireRequest {
    pub project: String,
    pub tool: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd_rel: Option<String>,
}

/// Host-to-guest outcome for a host build invocation.
///
/// Every variant is privacy-safe: stdout/stderr are redacted by the host and
/// refusal reasons never expose raw host paths, usernames, or OS internals.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HostBuildWireResponse {
    Completed {
        exit_code: i32,
        timed_out: bool,
        stdout: String,
        stderr: String,
        duration_ms: u64,
    },
    NeedsApproval {
        changed_scripts: Vec<String>,
        digest: String,
    },
    Refused {
        reason: String,
    },
}

/// Errors while reading or writing a length-prefixed host build frame.
#[derive(Debug, Error)]
pub enum HostBuildFrameError {
    #[error("connection closed")]
    Closed,
    #[error("empty host build frame")]
    EmptyFrame,
    #[error("host build frame of {size} bytes exceeds maximum of {max} bytes")]
    TooLarge { size: usize, max: usize },
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("malformed host build message: {0}")]
    Json(#[from] serde_json::Error),
}

/// Encodes `msg` as JSON and writes one length-prefixed frame, refusing frames
/// larger than `max_bytes`.
pub fn write_frame<T: Serialize>(
    w: &mut impl Write,
    msg: &T,
    max_bytes: usize,
) -> Result<(), HostBuildFrameError> {
    let payload = serde_json::to_vec(msg)?;
    if payload.is_empty() {
        return Err(HostBuildFrameError::EmptyFrame);
    }
    if payload.len() > max_bytes {
        return Err(HostBuildFrameError::TooLarge {
            size: payload.len(),
            max: max_bytes,
        });
    }
    let len = u32::try_from(payload.len()).map_err(|_| HostBuildFrameError::TooLarge {
        size: payload.len(),
        max: max_bytes,
    })?;
    w.write_all(&len.to_be_bytes())?;
    w.write_all(&payload)?;
    w.flush()?;
    Ok(())
}

/// Reads one length-prefixed JSON frame, rejecting zero-length frames and frames
/// larger than `max_bytes` before allocating the payload buffer.
pub fn read_frame<T: DeserializeOwned>(
    r: &mut impl Read,
    max_bytes: usize,
) -> Result<T, HostBuildFrameError> {
    let mut header = [0u8; FRAME_LEN_BYTES];
    let mut read_so_far = 0usize;
    while read_so_far < FRAME_LEN_BYTES {
        match r.read(&mut header[read_so_far..]) {
            Ok(0) => return Err(HostBuildFrameError::Closed),
            Ok(n) => read_so_far += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(HostBuildFrameError::Io(e)),
        }
    }
    let size = usize::try_from(u32::from_be_bytes(header)).map_err(|_| HostBuildFrameError::TooLarge {
        size: usize::MAX,
        max: max_bytes,
    })?;
    if size == 0 {
        return Err(HostBuildFrameError::EmptyFrame);
    }
    if size > max_bytes {
        return Err(HostBuildFrameError::TooLarge { size, max: max_bytes });
    }
    let mut buf = vec![0u8; size];
    r.read_exact(&mut buf).map_err(|e| {
        if e.kind() == io::ErrorKind::UnexpectedEof {
            HostBuildFrameError::Closed
        } else {
            HostBuildFrameError::Io(e)
        }
    })?;
    Ok(serde_json::from_slice(&buf)?)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests fail by panicking")]
mod tests {
    use std::io::Cursor;

    use super::*;

    #[test]
    fn request_round_trips_through_length_prefixed_frame() {
        let req = HostBuildWireRequest {
            project: "my-app".into(),
            tool: "cargo".into(),
            args: vec!["check".into(), "--workspace".into()],
            cwd_rel: Some("crates/core".into()),
        };
        let mut wire = Vec::new();
        write_frame(&mut wire, &req, MAX_REQUEST_BYTES).unwrap();

        let declared = u32::from_be_bytes(wire[..FRAME_LEN_BYTES].try_into().unwrap()) as usize;
        assert_eq!(declared + FRAME_LEN_BYTES, wire.len());

        let mut reader = Cursor::new(wire);
        let decoded: HostBuildWireRequest = read_frame(&mut reader, MAX_REQUEST_BYTES).unwrap();
        assert_eq!(decoded, req);
    }

    #[test]
    fn all_response_variants_round_trip_with_stable_tags() {
        let cases = [
            HostBuildWireResponse::Completed {
                exit_code: 0,
                timed_out: false,
                stdout: "Finished dev profile\n".into(),
                stderr: String::new(),
                duration_ms: 412,
            },
            HostBuildWireResponse::NeedsApproval {
                changed_scripts: vec!["Cargo.toml".into(), "build.rs".into()],
                digest: "a".repeat(64),
            },
            HostBuildWireResponse::Refused {
                reason: "a build is already running".into(),
            },
        ];

        for expected in cases {
            let json = serde_json::to_string(&expected).unwrap();
            assert!(json.contains("\"type\":"));
            let mut wire = Vec::new();
            write_frame(&mut wire, &expected, MAX_RESPONSE_BYTES).unwrap();
            let decoded: HostBuildWireResponse =
                read_frame(&mut Cursor::new(wire), MAX_RESPONSE_BYTES).unwrap();
            assert_eq!(decoded, expected);
        }
    }

    #[test]
    fn oversized_frames_are_rejected_on_write_and_read() {
        let huge = HostBuildWireRequest {
            project: "demo".into(),
            tool: "cargo".into(),
            args: vec!["x".repeat(MAX_REQUEST_BYTES)],
            cwd_rel: None,
        };
        let mut wire = Vec::new();
        let err = write_frame(&mut wire, &huge, MAX_REQUEST_BYTES).unwrap_err();
        assert!(matches!(err, HostBuildFrameError::TooLarge { .. }));
        assert!(wire.is_empty(), "oversized frame must not write partial bytes");

        // Header claiming a 2 GiB frame must be rejected before allocating.
        let fake_header = u32::try_from(2 * 1024 * 1024 * 1024usize).unwrap().to_be_bytes();
        let err =
            read_frame::<HostBuildWireRequest>(&mut Cursor::new(fake_header), MAX_REQUEST_BYTES).unwrap_err();
        assert!(matches!(
            err,
            HostBuildFrameError::TooLarge {
                max: MAX_REQUEST_BYTES,
                ..
            }
        ));
    }

    #[test]
    fn zero_length_and_truncated_frames_are_rejected() {
        let zero = 0u32.to_be_bytes();
        let err = read_frame::<HostBuildWireRequest>(&mut Cursor::new(zero), MAX_REQUEST_BYTES).unwrap_err();
        assert!(matches!(err, HostBuildFrameError::EmptyFrame));

        let err = read_frame::<HostBuildWireRequest>(&mut Cursor::new(Vec::<u8>::new()), MAX_REQUEST_BYTES)
            .unwrap_err();
        assert!(matches!(err, HostBuildFrameError::Closed));

        // Length says 20 bytes, body only has 3 bytes.
        let mut truncated = 20u32.to_be_bytes().to_vec();
        truncated.extend_from_slice(b"{}x");
        let err =
            read_frame::<HostBuildWireRequest>(&mut Cursor::new(truncated), MAX_REQUEST_BYTES).unwrap_err();
        assert!(matches!(err, HostBuildFrameError::Closed));
    }

    #[test]
    fn request_defaults_args_to_empty_when_omitted() {
        let raw = br#"{"project":"app","tool":"swift"}"#;
        let mut wire = u32::try_from(raw.len()).unwrap().to_be_bytes().to_vec();
        wire.extend_from_slice(raw);
        let decoded: HostBuildWireRequest = read_frame(&mut Cursor::new(wire), MAX_REQUEST_BYTES).unwrap();
        assert_eq!(decoded.project, "app");
        assert_eq!(decoded.tool, "swift");
        assert!(decoded.args.is_empty());
        assert_eq!(decoded.cwd_rel, None);
    }
}
