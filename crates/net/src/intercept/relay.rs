//! One watched connection, between the stack's channels and the exit's stream:
//! the guest's hello decides whether it is opened; opened, the guest's TLS ends
//! here and ours goes on to the host, and the plaintext between is read on its
//! way, never changed.

use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll};
use std::time::{Instant, SystemTime};

use rustls::pki_types::ServerName;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream, ReadBuf};
use tokio::sync::{Notify, mpsc};
use tokio_rustls::{TlsAcceptor, TlsConnector};

use super::exchanges::Exchanges;
use super::{Kind, Passed, Record, Watch};
use crate::exit::Stream;
use crate::sniff::{self, Peek2};

/// Room between the stack's channels and the TLS ends.
const DUPLEX: usize = 64 * 1024;
const CHUNK: usize = 32 * 1024;
/// A client hello larger than this is not read: the connection passes.
const HELLO_MAX: usize = 16 * 1024;

/// Carries one watched connection until both sides are done. A failure marks
/// `failed`, so the guest's connection is reset rather than closed in order.
pub(crate) async fn carry(
    up: Box<dyn Stream>,
    mut from_guest: mpsc::Receiver<Vec<u8>>,
    to_guest: mpsc::Sender<Vec<u8>>,
    wake: &Notify,
    failed: &AtomicBool,
    watch: Watch,
) {
    let (guest, inner) = tokio::io::duplex(DUPLEX);
    let (mut inner_rd, mut inner_wr) = tokio::io::split(inner);
    let done = Notify::new();
    let upload = async {
        let feed = async {
            while let Some(chunk) = from_guest.recv().await {
                if inner_wr.write_all(&chunk).await.is_err() {
                    return;
                }
                wake.notify_one();
            }
            let _ = inner_wr.shutdown().await;
        };
        tokio::select! {
            () = feed => {}
            () = done.notified() => {}
        }
    };
    let download = async {
        let mut buf = vec![0u8; CHUNK];
        while let Ok(n) = inner_rd.read(&mut buf).await {
            if n == 0 || to_guest.send(buf[..n].to_vec()).await.is_err() {
                break;
            }
            wake.notify_one();
        }
        drop(to_guest);
        wake.notify_one();
        done.notify_one();
    };
    let work = async {
        if serve(guest, up, &watch).await.is_err() {
            failed.store(true, Ordering::Release);
        }
    };
    tokio::join!(upload, download, work);
}

async fn serve(mut guest: DuplexStream, mut up: Box<dyn Stream>, w: &Watch) -> io::Result<()> {
    let j = &w.journal;
    if w.plain {
        return tee(guest, up, Exchanges::new(Arc::clone(j), w.host.clone())).await;
    }
    let (at, started) = (SystemTime::now(), Instant::now());
    let mut first = Vec::new();
    let hello = read_hello(&mut guest, &mut first).await?;
    let whole = j.learned.host_passes(&w.host);
    let why = match &hello {
        _ if !w.open => Some(Passed::ByList),
        _ if !j.trusted() => Some(Passed::NotTrusted),
        _ if whole.is_some() => whole,
        None => Some(Passed::Protocol),
        Some(h) if h.name.as_deref() != Some(w.host.as_str()) => Some(Passed::Protocol),
        Some(h)
            if h.alpn
                .as_ref()
                .is_some_and(|a| !a.iter().any(|p| p == b"http/1.1")) =>
        {
            Some(Passed::Protocol)
        }
        Some(h) if h.own_store => Some(Passed::Browser),
        Some(h) if j.learned.refused(&w.host, h.shape) => Some(Passed::Refused),
        Some(_) => None,
    };
    let record = |sent, received, kind| Record {
        host: w.host.clone(),
        at,
        duration: started.elapsed(),
        sent,
        received,
        kind,
    };
    if let Some(why) = why {
        up.write_all(&first).await?;
        // Flush before copy_bidirectional: buffered streams (e.g. Tor DataStream)
        // would otherwise withhold the ClientHello while waiting for the server.
        up.flush().await?;
        let moved = tokio::io::copy_bidirectional(&mut guest, &mut up).await;
        let (sent, received) = moved.as_ref().map_or((0, 0), |&(s, r)| (s, r));
        j.emit(record(sent + first.len() as u64, received, Kind::Passed(why)));
        return moved.map(|_| ());
    }
    let shape = hello.map_or(0, |h| h.shape);
    let Some(server) = j.server.clone() else {
        return Err(io::Error::other("no authority"));
    };
    let guest = match TlsAcceptor::from(server)
        .accept(Prefixed {
            first,
            at: 0,
            inner: guest,
        })
        .await
    {
        Ok(g) => g,
        Err(e) => {
            // The tool said it does not trust our certificate: its next
            // connections here pass. Any other failure is not learned from.
            if refused_certificate(&e) {
                j.learned.learn_refusal(&w.host, shape);
                j.emit(record(0, 0, Kind::Refused));
            }
            return Err(e);
        }
    };
    let name = ServerName::try_from(w.host.clone()).map_err(io::Error::other)?;
    let up = match TlsConnector::from(Arc::clone(&j.client)).connect(name, up).await {
        Ok(u) => u,
        Err(e) => {
            // Not a public certificate (a person's own endpoint): the tool
            // checks it itself from the next connection on, untouched.
            let kind = if unverified(&e) {
                j.learned.learn_unverified(&w.host);
                Kind::Unverified(e.to_string())
            } else {
                Kind::Failed(e.to_string())
            };
            j.emit(record(0, 0, kind));
            return Err(e);
        }
    };
    tee(guest, up, Exchanges::new(Arc::clone(j), w.host.clone())).await
}

/// Whether a failed handshake ended with the client's alert that it does not
/// trust the certificate (`unknown_ca`, or `bad_certificate` as Go sends).
fn refused_certificate(e: &io::Error) -> bool {
    use rustls::AlertDescription::{BadCertificate, CertificateUnknown, UnknownCA};
    matches!(
        e.get_ref()
            .and_then(|inner| inner.downcast_ref::<rustls::Error>()),
        Some(rustls::Error::AlertReceived(
            UnknownCA | BadCertificate | CertificateUnknown
        ))
    )
}

/// Whether our own handshake failed on the host's certificate.
fn unverified(e: &io::Error) -> bool {
    matches!(
        e.get_ref()
            .and_then(|inner| inner.downcast_ref::<rustls::Error>()),
        Some(rustls::Error::InvalidCertificate(_))
    )
}

/// The guest's first bytes until they hold a whole client hello (kept in
/// `first`), or show they never will.
async fn read_hello(guest: &mut DuplexStream, first: &mut Vec<u8>) -> io::Result<Option<sniff::Hello>> {
    let mut buf = [0u8; 4096];
    loop {
        match sniff::hello(first) {
            Peek2::Hello(h) => return Ok(Some(h)),
            Peek2::No => return Ok(None),
            Peek2::More if first.len() >= HELLO_MAX => return Ok(None),
            Peek2::More => {}
        }
        let n = guest.read(&mut buf).await?;
        if n == 0 {
            return Ok(None);
        }
        first.extend_from_slice(&buf[..n]);
    }
}

/// Moves plaintext both ways, unchanged, the journal reading a copy.
async fn tee<G, U>(guest: G, up: U, ex: Exchanges) -> io::Result<()>
where
    G: AsyncRead + AsyncWrite + Unpin,
    U: AsyncRead + AsyncWrite + Unpin,
{
    let ex = std::sync::Mutex::new(ex);
    let moved = carry_plain(guest, up, &ex).await;
    ex.into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .close();
    moved
}

async fn carry_plain<G, U>(guest: G, up: U, ex: &std::sync::Mutex<Exchanges>) -> io::Result<()>
where
    G: AsyncRead + AsyncWrite + Unpin,
    U: AsyncRead + AsyncWrite + Unpin,
{
    let lock = || ex.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut gr, mut gw) = tokio::io::split(guest);
    let (mut ur, mut uw) = tokio::io::split(up);
    let upload = async {
        let mut buf = vec![0u8; CHUNK];
        loop {
            let n = gr.read(&mut buf).await?;
            if n == 0 {
                return uw.shutdown().await;
            }
            lock().sent(&buf[..n]);
            uw.write_all(&buf[..n]).await?;
            // TLS keeps records it could not write yet until a flush: without
            // it, the end of a large message would wait for the next one.
            uw.flush().await?;
        }
    };
    let download = async {
        let mut buf = vec![0u8; CHUNK];
        loop {
            let n = ur.read(&mut buf).await?;
            if n == 0 {
                return gw.shutdown().await;
            }
            gw.write_all(&buf[..n]).await?;
            gw.flush().await?;
            lock().received(&buf[..n]);
        }
    };
    tokio::try_join!(upload, download).map(|_| ())
}

/// The guest's stream with the bytes already read for its hello put back first.
struct Prefixed {
    first: Vec<u8>,
    at: usize,
    inner: DuplexStream,
}

impl AsyncRead for Prefixed {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if self.at < self.first.len() {
            let n = (self.first.len() - self.at).min(buf.remaining());
            let at = self.at;
            buf.put_slice(&self.first[at..at + n]);
            self.at += n;
            return Poll::Ready(Ok(()));
        }
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl AsyncWrite for Prefixed {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}
