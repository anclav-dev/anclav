//! The `ProxyCommand` side: joins standard input and output to a machine's ssh
//! socket. It needs nothing but the socket's path, so a command copied from the app
//! works from any terminal, whatever data directory the app was started with.

use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::Path;

use crate::Result;

const BUFFER: usize = 64 * 1024;

pub fn proxy(socket: &Path) -> Result<()> {
    let stream = UnixStream::connect(socket)
        .map_err(|e| format!("is the machine running? {}: {e}", socket.display()))?;
    pipe_stream(stream)
}

/// Connects to `socket` and pipes stdin/stdout; when connecting fails with
/// `NotFound` or `ConnectionRefused`, calls `recover` once with that error
/// kind, keeps its returned guard alive for the duration of the pipe (e.g. a
/// server route relay), and retries connecting.
pub fn connect_or_run<G>(socket: &Path, recover: impl FnOnce(io::ErrorKind) -> Result<G>) -> Result<()> {
    connect_if_ready_or_run(socket, || true, recover)
}

/// Connects to `socket` and pipes stdin/stdout. Takes the direct fast path
/// only when `fast_path_ready()` returns `true`; otherwise invokes `recover`
/// with `ErrorKind::NotConnected` (or with `NotFound` / `ConnectionRefused`
/// when the fast-path connect fails), keeps the returned guard alive for the
/// pipe's lifetime, and connects afterwards.
pub fn connect_if_ready_or_run<G>(
    socket: &Path,
    fast_path_ready: impl FnOnce() -> bool,
    recover: impl FnOnce(io::ErrorKind) -> Result<G>,
) -> Result<()> {
    let (_guard, stream) = connect_if_ready_or_recover(socket, fast_path_ready, recover)?;
    pipe_stream(stream)
}

fn connect_if_ready_or_recover<G>(
    socket: &Path,
    fast_path_ready: impl FnOnce() -> bool,
    recover: impl FnOnce(io::ErrorKind) -> Result<G>,
) -> Result<(Option<G>, UnixStream)> {
    if !fast_path_ready() {
        let guard = recover(io::ErrorKind::NotConnected)?;
        let stream = UnixStream::connect(socket)
            .map_err(|e| format!("is the machine running? {}: {e}", socket.display()))?;
        return Ok((Some(guard), stream));
    }
    match UnixStream::connect(socket) {
        Ok(stream) => Ok((None, stream)),
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
            ) =>
        {
            let guard = recover(e.kind())?;
            let stream = UnixStream::connect(socket)
                .map_err(|e2| format!("is the machine running? {}: {e2}", socket.display()))?;
            Ok((Some(guard), stream))
        }
        Err(e) => Err(format!("is the machine running? {}: {e}", socket.display()).into()),
    }
}

fn pipe_stream(stream: UnixStream) -> Result<()> {
    let mut to_guest = stream.try_clone()?;
    let mut from_guest = stream;
    let upload = std::thread::spawn(move || {
        let _ = pipe(&mut io::stdin().lock(), &mut to_guest);
        let _ = to_guest.shutdown(Shutdown::Write);
    });
    pipe(&mut from_guest, &mut io::stdout().lock())?;
    drop(upload);
    Ok(())
}

fn pipe(from: &mut impl Read, to: &mut impl Write) -> io::Result<()> {
    let mut buf = vec![0u8; BUFFER];
    loop {
        let n = from.read(&mut buf)?;
        if n == 0 {
            return Ok(());
        }
        to.write_all(&buf[..n])?;
        to.flush()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn a_stopped_machine_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let err = proxy(&dir.path().join("ssh.sock")).unwrap_err().to_string();
        assert!(err.contains("is the machine running?"), "{err}");
    }

    #[test]
    fn bytes_pass_unchanged() {
        let mut out = Vec::new();
        pipe(&mut &b"hello"[..], &mut out).unwrap();
        assert_eq!(out, b"hello");
    }

    #[test]
    fn fast_path_connects_without_invoking_recovery() {
        let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
        let sock = dir.path().join("ssh.sock");
        let _listener = UnixListener::bind(&sock).unwrap();
        let recovered = AtomicBool::new(false);
        let (guard, _stream) = connect_if_ready_or_recover(
            &sock,
            || true,
            |_| {
                recovered.store(true, Ordering::SeqCst);
                Ok(())
            },
        )
        .unwrap();
        assert!(guard.is_none());
        assert!(!recovered.load(Ordering::SeqCst));
    }

    #[test]
    fn not_ready_bypasses_fast_path_and_invokes_recovery() {
        let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
        let sock = dir.path().join("ssh.sock");
        let _listener = UnixListener::bind(&sock).unwrap();
        let recovered = AtomicBool::new(false);
        let (guard, _stream) = connect_if_ready_or_recover(
            &sock,
            || false,
            |kind| {
                assert_eq!(kind, io::ErrorKind::NotConnected);
                recovered.store(true, Ordering::SeqCst);
                Ok(())
            },
        )
        .unwrap();
        assert!(guard.is_some());
        assert!(recovered.load(Ordering::SeqCst));
    }

    #[test]
    fn missing_socket_invokes_recovery_and_retries() {
        let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
        let sock = dir.path().join("ssh.sock");
        let (guard, _stream) = connect_if_ready_or_recover(
            &sock,
            || true,
            |kind| {
                assert_eq!(kind, io::ErrorKind::NotFound);
                let listener = UnixListener::bind(&sock)?;
                Ok(listener)
            },
        )
        .unwrap();
        assert!(guard.is_some());
    }
}
