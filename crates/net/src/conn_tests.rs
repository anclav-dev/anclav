#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers fail the test on purpose"
)]

//! Tests that `conn::relay` and `intercept::carry` flush buffered upstream
//! streams (such as Arti's `DataStream`) after every write without waiting
//! for half-close or shutdown.

use std::io;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream, ReadBuf};
use tokio::sync::{Notify, mpsc};

use super::relay;
use crate::exit::{Host, Target};
use crate::intercept::{Journal, Kind, Passed, Record, Watched, carry};

const IO_TIMEOUT: Duration = Duration::from_secs(2);
const DUPLEX_BUF: usize = 64 * 1024;

/// A mock stream that withholds all written bytes from its peer until
/// `AsyncWrite::poll_flush` (or `poll_shutdown`) is explicitly called,
/// reproducing `arti_client::DataStream`'s cell-buffering behavior.
struct FlushGatedStream {
    inner: DuplexStream,
    buffered: Vec<u8>,
}

impl FlushGatedStream {
    fn pair() -> (Self, DuplexStream) {
        let (client, peer) = tokio::io::duplex(DUPLEX_BUF);
        (
            Self {
                inner: client,
                buffered: Vec::new(),
            },
            peer,
        )
    }

    fn poll_drain_buffer(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        while !self.buffered.is_empty() {
            match Pin::new(&mut self.inner).poll_write(cx, &self.buffered) {
                Poll::Ready(Ok(0)) => {
                    return Poll::Ready(Err(io::Error::new(
                        io::ErrorKind::WriteZero,
                        "flush-gated peer closed",
                    )));
                }
                Poll::Ready(Ok(n)) => {
                    self.buffered.drain(..n);
                }
                Poll::Ready(Err(e)) => return Poll::Ready(Err(e)),
                Poll::Pending => return Poll::Pending,
            }
        }
        Poll::Ready(Ok(()))
    }
}

impl AsyncRead for FlushGatedStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl AsyncWrite for FlushGatedStream {
    fn poll_write(mut self: Pin<&mut Self>, _cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        self.buffered.extend_from_slice(buf);
        Poll::Ready(Ok(buf.len()))
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.poll_drain_buffer(cx) {
            Poll::Ready(Ok(())) => Pin::new(&mut self.inner).poll_flush(cx),
            other => other,
        }
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.poll_drain_buffer(cx) {
            Poll::Ready(Ok(())) => Pin::new(&mut self.inner).poll_shutdown(cx),
            other => other,
        }
    }
}

async fn read_exact_timed(peer: &mut DuplexStream, want: &[u8]) {
    let mut got = vec![0u8; want.len()];
    tokio::time::timeout(IO_TIMEOUT, peer.read_exact(&mut got))
        .await
        .expect("timed out waiting for flushed bytes from upstream")
        .unwrap();
    assert_eq!(got, want);
}

#[tokio::test]
async fn conn_relay_flushes_every_chunk_to_buffered_upstream() {
    let (upstream, mut peer) = FlushGatedStream::pair();
    let (to_exit, from_guest) = mpsc::channel::<Vec<u8>>(4);
    let (to_guest, mut from_exit) = mpsc::channel::<Vec<u8>>(4);
    let wake = Arc::new(Notify::new());
    let failed = Arc::new(AtomicBool::new(false));

    let task_wake = Arc::clone(&wake);
    let task_failed = Arc::clone(&failed);
    let handle = tokio::spawn(async move {
        relay(Box::new(upstream), from_guest, to_guest, &task_wake, &task_failed).await;
    });

    // Keep `to_exit` open: peer must receive the first chunk without any shutdown.
    let first = b"client-hello-payload";
    to_exit.send(first.to_vec()).await.unwrap();
    read_exact_timed(&mut peer, first).await;

    let reply = b"server-hello-reply";
    peer.write_all(reply).await.unwrap();
    let got = tokio::time::timeout(IO_TIMEOUT, from_exit.recv())
        .await
        .expect("timed out waiting for peer reply")
        .unwrap();
    assert_eq!(got, reply);

    // Second chunk while still open must also flush immediately.
    let second = b"application-data-frame";
    to_exit.send(second.to_vec()).await.unwrap();
    read_exact_timed(&mut peer, second).await;

    drop(to_exit);
    let mut eof = [0u8; 1];
    assert_eq!(
        tokio::time::timeout(IO_TIMEOUT, peer.read(&mut eof))
            .await
            .unwrap()
            .unwrap(),
        0
    );
    drop(peer);
    tokio::time::timeout(IO_TIMEOUT, handle).await.unwrap().unwrap();
    assert!(!failed.load(Ordering::Acquire));
}

#[tokio::test]
async fn intercept_passthrough_flushes_first_and_subsequent_chunks_to_buffered_upstream() {
    const HOST: &str = "check.example.test";
    let (upstream, mut peer) = FlushGatedStream::pair();
    let records: Arc<Mutex<Vec<Record>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&records);
    let journal = Arc::new(
        Journal::new(
            None,
            vec![Watched {
                host: HOST.into(),
                port: 443,
                open: false,
            }],
            Arc::new(AtomicBool::new(false)),
            Arc::new(move |r| sink.lock().unwrap().push(r)),
        )
        .unwrap(),
    );
    let watch = journal
        .watch(
            &Target {
                host: Host::Name(HOST.into()),
                port: 443,
            },
            false,
        )
        .unwrap();

    let (to_exit, from_guest) = mpsc::channel::<Vec<u8>>(4);
    let (to_guest, mut from_exit) = mpsc::channel::<Vec<u8>>(4);
    let wake = Arc::new(Notify::new());
    let failed = Arc::new(AtomicBool::new(false));
    let task_wake = Arc::clone(&wake);
    let task_failed = Arc::clone(&failed);
    let handle = tokio::spawn(async move {
        carry(
            Box::new(upstream),
            from_guest,
            to_guest,
            &task_wake,
            &task_failed,
            watch,
        )
        .await;
    });

    // `first` is read by `read_hello` and written directly via `up.write_all(&first)`
    // before `copy_bidirectional`; without `up.flush()`, the peer never sees it.
    let first = b"NON-TLS-CLIENT-HELLO";
    to_exit.send(first.to_vec()).await.unwrap();
    read_exact_timed(&mut peer, first).await;

    let reply = b"SERVER-HELLO";
    peer.write_all(reply).await.unwrap();
    let got = tokio::time::timeout(IO_TIMEOUT, from_exit.recv())
        .await
        .expect("timed out waiting for passthrough reply")
        .unwrap();
    assert_eq!(got, reply);

    // Subsequent chunks go through `copy_bidirectional` and must also flush while open.
    let second = b"CLIENT-KEY-EXCHANGE";
    to_exit.send(second.to_vec()).await.unwrap();
    read_exact_timed(&mut peer, second).await;

    drop(to_exit);
    let mut eof = [0u8; 1];
    assert_eq!(
        tokio::time::timeout(IO_TIMEOUT, peer.read(&mut eof))
            .await
            .unwrap()
            .unwrap(),
        0
    );
    drop(peer);
    tokio::time::timeout(IO_TIMEOUT, handle).await.unwrap().unwrap();
    assert!(!failed.load(Ordering::Acquire));

    let recs = records.lock().unwrap();
    assert_eq!(recs.len(), 1);
    assert!(matches!(recs[0].kind, Kind::Passed(Passed::ByList)));
    assert_eq!(recs[0].sent, u64::try_from(first.len() + second.len()).unwrap());
    assert_eq!(recs[0].received, u64::try_from(reply.len()).unwrap());
}

#[tokio::test]
async fn intercept_plain_tee_flushes_every_chunk_to_buffered_upstream() {
    const HOST: &str = "plain.example.test";
    let (upstream, mut peer) = FlushGatedStream::pair();
    let records: Arc<Mutex<Vec<Record>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&records);
    let journal = Arc::new(
        Journal::new(
            None,
            vec![Watched {
                host: HOST.into(),
                port: 80,
                open: true,
            }],
            Arc::new(AtomicBool::new(false)),
            Arc::new(move |r| sink.lock().unwrap().push(r)),
        )
        .unwrap(),
    );
    let watch = journal
        .watch(
            &Target {
                host: Host::Name(HOST.into()),
                port: 80,
            },
            true,
        )
        .unwrap();

    let (to_exit, from_guest) = mpsc::channel::<Vec<u8>>(4);
    let (to_guest, mut from_exit) = mpsc::channel::<Vec<u8>>(4);
    let wake = Arc::new(Notify::new());
    let failed = Arc::new(AtomicBool::new(false));
    let task_wake = Arc::clone(&wake);
    let task_failed = Arc::clone(&failed);
    let handle = tokio::spawn(async move {
        carry(
            Box::new(upstream),
            from_guest,
            to_guest,
            &task_wake,
            &task_failed,
            watch,
        )
        .await;
    });

    let req = b"GET /ping HTTP/1.1\r\nHost: plain.example.test\r\n\r\n";
    to_exit.send(req.to_vec()).await.unwrap();
    read_exact_timed(&mut peer, req).await;

    let resp = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok";
    peer.write_all(resp).await.unwrap();
    let got = tokio::time::timeout(IO_TIMEOUT, from_exit.recv())
        .await
        .expect("timed out waiting for plain tee reply")
        .unwrap();
    assert_eq!(got, resp);

    drop(to_exit);
    drop(peer);
    tokio::time::timeout(IO_TIMEOUT, handle).await.unwrap().unwrap();
    assert!(!failed.load(Ordering::Acquire));
}
