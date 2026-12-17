//! Through another of the person's servers (ADR 0019): each connection to the
//! route's socket runs `ssh -W <host>:<port>` to that server — its own pinned
//! host key, agent and route, sharing its `ControlMaster` when one is up — and
//! carries the bytes over one end of a socket pair. The far server speaks
//! first (its SSH banner), so the dialer waits for those bytes: a server it
//! could not get to is told as the route's failure, in ssh's own words, before
//! the main ssh gives up. ssh ends when the stream is dropped, and a thread
//! waits for it (and drains what it says) so it never stays a zombie.

use std::io::{self, Read};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream as StdUnixStream;
use std::pin::Pin;
use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};
use std::time::Duration;

use anclav_domain::ServerHop;
use anclav_net::{ExitError, Upstream, Why};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, ReadBuf};
use tokio::net::UnixStream;
use tokio::sync::oneshot;

use crate::command::Call;

/// Getting to the other server and from there to this one's banner.
const FIRST_BYTES_TIMEOUT: Duration = Duration::from_secs(40);
/// How long ssh's last words are waited for once it ended.
const LAST_WORDS: Duration = Duration::from_secs(2);
/// What of ssh's words is kept; the rest is read and dropped.
const WORDS_MAX: usize = 4096;
/// What ssh says when it got to the other server but not on from there.
const PAST_THE_OTHER_SERVER: [&str; 3] = ["open failed", "connect failed", "forwarding failed"];

/// The bytes of one `ssh -W`: what it already gave, then the socket.
struct JumpStream {
    first: io::Cursor<Vec<u8>>,
    io: UnixStream,
}

impl AsyncRead for JumpStream {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        let pos = usize::try_from(this.first.position()).unwrap_or(usize::MAX);
        let rest = this.first.get_ref().get(pos..).unwrap_or_default();
        if !rest.is_empty() {
            let n = rest.len().min(buf.remaining());
            buf.put_slice(rest.get(..n).unwrap_or_default());
            this.first
                .set_position(this.first.position() + u64::try_from(n).unwrap_or(u64::MAX));
            return Poll::Ready(Ok(()));
        }
        Pin::new(&mut this.io).poll_read(cx, buf)
    }
}

impl AsyncWrite for JumpStream {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.get_mut().io).poll_write(cx, buf)
    }
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().io).poll_flush(cx)
    }
    /// Half-closes the socket: ssh reads the end of its input.
    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().io).poll_shutdown(cx)
    }
}

/// One connection through the other server: `call` is its `ssh -W …`.
pub(crate) async fn connect(call: &Call) -> Result<Upstream, ExitError> {
    let (local, theirs) = StdUnixStream::pair().map_err(ExitError::Connect)?;
    let output = OwnedFd::from(theirs.try_clone().map_err(ExitError::Connect)?);
    let mut ssh = call
        .command()
        .stdin(Stdio::from(OwnedFd::from(theirs)))
        .stdout(Stdio::from(output))
        .stderr(Stdio::piped())
        .spawn()
        .map_err(ExitError::Connect)?;
    let said = Arc::new(Mutex::new(Vec::new()));
    let (ended, gone) = oneshot::channel();
    let (stderr, kept) = (ssh.stderr.take(), Arc::clone(&said));
    std::thread::Builder::new()
        .name("server-route-jump".into())
        .spawn(move || {
            if let Some(mut stderr) = stderr {
                let mut chunk = [0u8; 1024];
                while let Ok(n) = stderr.read(&mut chunk) {
                    if n == 0 {
                        break;
                    }
                    let mut words = kept.lock().unwrap_or_else(PoisonError::into_inner);
                    let room = WORDS_MAX.saturating_sub(words.len());
                    words.extend_from_slice(chunk.get(..n.min(room)).unwrap_or_default());
                }
            }
            let _ = ssh.wait();
            let _ = ended.send(());
        })
        .map_err(ExitError::Connect)?;
    local.set_nonblocking(true).map_err(ExitError::Connect)?;
    let mut io = UnixStream::from_std(local).map_err(ExitError::Connect)?;
    let mut first = vec![0; 256];
    match tokio::time::timeout(FIRST_BYTES_TIMEOUT, io.read(&mut first)).await {
        Ok(Ok(n)) if n > 0 => {
            first.truncate(n);
            Ok(Upstream {
                io: Box::new(JumpStream {
                    first: io::Cursor::new(first),
                    io,
                }),
                socket: None,
            })
        }
        Ok(_) => {
            drop(io);
            let _ = tokio::time::timeout(LAST_WORDS, gone).await;
            let words = String::from_utf8_lossy(&said.lock().unwrap_or_else(PoisonError::into_inner))
                .trim()
                .to_owned();
            Err(ExitError::Down {
                why: Why::ProxyUnreachable,
                detail: Some(if words.is_empty() {
                    "ssh ended without a word".to_owned()
                } else {
                    words
                }),
            })
        }
        Err(_) => Err(ExitError::Down {
            why: Why::ProxyTimedOut,
            detail: Some("the other server gave no answer in time".to_owned()),
        }),
    }
}

/// Which part failed: the other server (not reached, or it refused the app),
/// or this one (the other server got no further).
pub(crate) fn classify(e: &ExitError) -> (ServerHop, String) {
    let said = match e {
        ExitError::Down { detail: Some(d), .. } => d.clone(),
        other => other.to_string(),
    };
    let hop = if PAST_THE_OTHER_SERVER.iter().any(|w| said.contains(w)) {
        ServerHop::Server
    } else {
        ServerHop::Route
    };
    (hop, format!("through the other server: {said}"))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails by panicking")]

    use tokio::io::AsyncWriteExt;

    use super::*;

    fn sh(script: &str) -> Call {
        Call {
            program: "/bin/sh".into(),
            args: vec!["-c".into(), script.into()],
            env: Vec::new(),
        }
    }

    #[tokio::test]
    async fn the_far_banner_comes_first_and_bytes_go_both_ways() {
        let mut up = connect(&sh("printf 'SSH-2.0-far\\r\\n'; cat")).await.unwrap();
        up.io.write_all(b"hello\n").await.unwrap();
        up.io.shutdown().await.unwrap();
        let mut got = String::new();
        let read = tokio::time::timeout(Duration::from_secs(10), up.io.read_to_string(&mut got));
        read.await.expect("a shutdown closes ssh's input").unwrap();
        assert_eq!(got, "SSH-2.0-far\r\nhello\n");
    }

    #[tokio::test]
    async fn a_failure_is_told_in_ssh_words_and_by_which_part() {
        let other = connect(&sh(
            "echo 'ssh: connect to host 198.51.100.9 port 22: Connection refused' >&2; exit 255",
        ))
        .await
        .unwrap_err();
        let (hop, said) = classify(&other);
        assert_eq!(hop, ServerHop::Route, "{said}");
        assert!(said.contains("port 22: Connection refused"), "{said}");

        let past = connect(&sh(
            "echo 'channel 0: open failed: connect failed: No route to host' >&2; exit 255",
        ))
        .await
        .unwrap_err();
        assert_eq!(classify(&past).0, ServerHop::Server);

        let silent = connect(&sh("exit 255")).await.unwrap_err();
        assert!(classify(&silent).1.ends_with("ssh ended without a word"));
    }
}
