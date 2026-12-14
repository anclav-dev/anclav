//! How an install in the machine stands while the guest agent works on it: the
//! download's bytes (with its size when the server says it), then checking,
//! unpacking and linking. Sent a few times a second at most.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::PlainName;

/// The guest agent tells how an install stands at most this often.
pub const PROGRESS_EVERY: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum InstallStep {
    /// `total`: the size the server gave; none when it gave none.
    Downloading {
        done: u64,
        total: Option<u64>,
    },
    /// Streaming a verified artifact from the host's local cache into the machine.
    FromCache {
        done: u64,
        total: u64,
    },
    /// Comparing the download with its vendor's digest.
    Verifying,
    Unpacking,
    Linking,
}

/// One package's install as it stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallProgress {
    pub package: PlainName,
    #[serde(flatten)]
    pub step: InstallStep,
}

/// Whether a download's progress is told now: the first time, and then once
/// [`PROGRESS_EVERY`] passed since the last time.
pub fn progress_due(last: Option<Instant>, now: Instant) -> bool {
    last.is_none_or(|at| now.duration_since(at) >= PROGRESS_EVERY)
}

/// The size an HTTP response says it has, from the headers curl wrote (`-D`):
/// the last response's, as redirects come first.
pub fn content_length(headers: &str) -> Option<u64> {
    let last = headers.rsplit("HTTP/").next()?;
    last.lines().find_map(|l| {
        let (name, value) = l.split_once(':')?;
        name.trim()
            .eq_ignore_ascii_case("content-length")
            .then(|| value.trim().parse().ok())
            .flatten()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_is_told_a_few_times_a_second() {
        let t = Instant::now();
        assert!(progress_due(None, t));
        assert!(!progress_due(Some(t), t + PROGRESS_EVERY / 2));
        assert!(progress_due(Some(t), t + PROGRESS_EVERY));
    }

    #[test]
    fn the_size_is_the_last_responses() {
        let headers = "HTTP/2 302\r\nlocation: https://objects.example/x\r\ncontent-length: 0\r\n\r\n\
                       HTTP/2 200\r\nContent-Type: application/octet-stream\r\nContent-Length: 411000000\r\n\r\n";
        assert_eq!(content_length(headers), Some(411_000_000));
        assert_eq!(
            content_length("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n"),
            None
        );
        assert_eq!(content_length(""), None);
    }

    #[test]
    fn a_step_reads_as_the_page_reads_it() {
        let p = InstallProgress {
            package: PlainName::try_from("kimi".to_owned()).unwrap(),
            step: InstallStep::Downloading {
                done: 10,
                total: Some(100),
            },
        };
        let json = serde_json::to_string(&p).unwrap();
        assert_eq!(
            json,
            r#"{"package":"kimi","step":"downloading","done":10,"total":100}"#
        );
        assert_eq!(serde_json::from_str::<InstallProgress>(&json).unwrap(), p);
        let v = serde_json::to_string(&InstallStep::Verifying).unwrap();
        assert_eq!(v, r#"{"step":"verifying"}"#);
        let c = serde_json::to_string(&InstallStep::FromCache { done: 5, total: 10 }).unwrap();
        assert_eq!(c, r#"{"step":"from_cache","done":5,"total":10}"#);
    }
}
