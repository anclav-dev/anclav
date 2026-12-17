//! Ephemeral single-use loopback binary `WebSocket` bridge (`127.0.0.1:0`)
//! connecting `WebView`'s native `WebSocket` directly to `<run_dir>/view.sock`.
//!
//! Eliminates base64 encoding, JSON serialization, and Tauri IPC per VNC frame
//! on both macOS (`WKWebView`) and Linux (`WebKitGTK`). Security properties:
//! - Loopback-only (`127.0.0.1:0`, random ephemeral port).
//! - Single-use 256-bit random path token verified in constant time.
//! - Listener closes as soon as one connection presents the token (or after
//!   10 s). Connections are read side by side, at most [`MAX_PENDING`] at once
//!   and each for [`HANDSHAKE_BUDGET`] in all, so no other connection (a page
//!   in the person's own browser probing loopback ports, a silent or trickling
//!   one) keeps the view's own from being heard; those get 403 or are dropped.
//! - Tracked in `shared.views` so dock/popout/reload/close/panic-lock severs
//!   both the `TcpStream` and guest `UnixStream` synchronously.
//! - `TCP_NODELAY` enabled for instant pointer/scroll/keyboard delivery.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use anclav_app::MachineRuntime;
use rand::RngCore;
use tauri::{AppHandle, Manager};

#[path = "browser_ws_frame.rs"]
mod frame;

use self::frame::{compute_accept_key, read_http_request, read_ws_frame, validate_handshake, write_ws_frame};
use crate::Shared;
use crate::browser::ViewWsInfo;
use crate::browser_lease::ViewerLeaseGuard;
use crate::error::{CommandError, CommandResult};

const ACCEPT_TIMEOUT: Duration = Duration::from_secs(10);
/// Connections read at once; more wait in the listener's queue.
const MAX_PENDING: usize = 16;
/// The whole request must arrive in this long; the webview sends it at once.
const HANDSHAKE_BUDGET: Duration = Duration::from_secs(2);
const READ_CHUNK: usize = 64 * 1024;

type LeaseStart = Box<dyn FnOnce() -> ViewerLeaseGuard + Send>;

/// Synchronous cancellation handle for an active or listening loopback VNC
/// `WebSocket` bridge.
#[derive(Debug, Clone)]
pub struct ViewWsHandle {
    cancelled: Arc<AtomicBool>,
    unix: Arc<UnixStream>,
    tcp: Arc<Mutex<Option<TcpStream>>>,
}

impl ViewWsHandle {
    /// Immediately cancels waiting accept and shuts down both sockets so all
    /// bridge threads exit promptly.
    pub fn close(&self) {
        self.cancelled.store(true, Ordering::Release);
        let _ = self.unix.shutdown(Shutdown::Both);
        let guard = self.tcp.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(stream) = guard.as_ref() {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }
}

struct PendingViewWs {
    listener: TcpListener,
    unix: UnixStream,
    token: String,
    cancelled: Arc<AtomicBool>,
    tcp: Arc<Mutex<Option<TcpStream>>>,
}

impl PendingViewWs {
    fn spawn(self, lease_start: Option<LeaseStart>, on_done: impl FnOnce() + Send + 'static) {
        thread::spawn(move || {
            let Self {
                listener,
                unix,
                token,
                cancelled,
                tcp,
            } = self;
            let view = accept_view(&listener, &token, &cancelled);
            drop(listener);
            match view.map(|stream| keep_for_close(stream, &tcp, &cancelled)) {
                Some(Ok(stream)) => {
                    let _ = bridge(stream, unix, &cancelled, lease_start);
                }
                _ => {
                    let _ = unix.shutdown(Shutdown::Both);
                }
            }
            *tcp.lock().unwrap_or_else(PoisonError::into_inner) = None;
            on_done();
        });
    }
}

fn prepare_view_ws(view_socket: &Path) -> io::Result<(String, ViewWsHandle, PendingViewWs)> {
    let unix = UnixStream::connect(view_socket)?;
    let unix_for_handle = Arc::new(unix.try_clone()?);
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    listener.set_nonblocking(true)?;

    let mut raw = [0u8; 32];
    rand::rng().fill_bytes(&mut raw);
    let token = anclav_domain::hex_encode(&raw);
    let url = format!("ws://127.0.0.1:{port}/{token}");
    let cancelled = Arc::new(AtomicBool::new(false));
    let tcp = Arc::new(Mutex::new(None));
    let handle = ViewWsHandle {
        cancelled: Arc::clone(&cancelled),
        unix: unix_for_handle,
        tcp: Arc::clone(&tcp),
    };
    let pending = PendingViewWs {
        listener,
        unix,
        token,
        cancelled,
        tcp,
    };
    Ok((url, handle, pending))
}

/// Opens a single-use binary `WebSocket` endpoint bridged to `view_socket`,
/// returning its URL and a handle that synchronously severs the bridge.
/// Connects to `view_socket` eagerly so callers fail fast if the screen isn't ready.
#[cfg_attr(not(test), allow(dead_code))]
pub fn spawn_view_ws(view_socket: &Path) -> io::Result<(String, ViewWsHandle)> {
    let (url, handle, pending) = prepare_view_ws(view_socket)?;
    pending.spawn(None, || {});
    Ok((url, handle))
}

/// Opens a loopback `WebSocket` VNC bridge for `id` and tracks it in
/// `shared.views` under `owner` so lifecycle events sever it synchronously.
pub(crate) fn open_tracked(
    app: &AppHandle,
    shared: &Shared,
    owner: &str,
    id: &str,
) -> CommandResult<ViewWsInfo> {
    let profile = shared.core.profile(id)?;
    let socket = shared.core.runtime.view_socket(&profile.id);
    let (url, handle, pending) = prepare_view_ws(&socket).map_err(CommandError::failed)?;
    shared.views.close_owned(owner);
    let key = shared.views.track(
        owner,
        Box::new(move || {
            handle.close();
        }),
    );
    let lease_app = app.clone();
    let lease_id = profile.id;
    let app = app.clone();
    pending.spawn(
        Some(Box::new(move || {
            Manager::state::<Shared>(&lease_app)
                .viewer_leases
                .acquire_app(&lease_app, lease_id)
        })),
        move || {
            Manager::state::<Shared>(&app).views.forget(key);
        },
    );
    Ok(ViewWsInfo {
        url,
        local: profile.location.is_local(),
    })
}

/// The first connection that presents `token` within [`ACCEPT_TIMEOUT`].
/// Each connection is read on a thread of its own, so strays never hold up
/// the view's; when [`MAX_PENDING`] are being read, new ones wait queued.
fn accept_view(listener: &TcpListener, token: &str, cancelled: &Arc<AtomicBool>) -> Option<TcpStream> {
    let deadline = Instant::now() + ACCEPT_TIMEOUT;
    let token: Arc<str> = Arc::from(token);
    let pending = Arc::new(AtomicUsize::new(0));
    let (heard, view) = mpsc::channel();
    loop {
        if cancelled.load(Ordering::Acquire) || Instant::now() >= deadline {
            return None;
        }
        if let Ok(stream) = view.try_recv() {
            return Some(stream);
        }
        if pending.load(Ordering::Acquire) >= MAX_PENDING {
            thread::sleep(Duration::from_millis(10));
            continue;
        }
        match listener.accept() {
            Ok((stream, _)) => {
                pending.fetch_add(1, Ordering::AcqRel);
                let (token, cancelled, in_flight, heard) = (
                    Arc::clone(&token),
                    Arc::clone(cancelled),
                    Arc::clone(&pending),
                    heard.clone(),
                );
                let budget = deadline.min(Instant::now() + HANDSHAKE_BUDGET);
                let started = thread::Builder::new()
                    .name("view-ws-handshake".into())
                    .spawn(move || {
                        if let Ok(Some(stream)) = handshake(stream, &token, &cancelled, budget) {
                            let _ = heard.send(stream);
                        }
                        in_flight.fetch_sub(1, Ordering::AcqRel);
                    });
                if started.is_err() {
                    pending.fetch_sub(1, Ordering::AcqRel);
                }
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(10)),
            Err(_) => return None,
        }
    }
}

/// Puts the view's connection where a close severs it.
fn keep_for_close(
    stream: TcpStream,
    tcp_slot: &Mutex<Option<TcpStream>>,
    cancelled: &AtomicBool,
) -> io::Result<TcpStream> {
    *tcp_slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(stream.try_clone()?);
    if cancelled.load(Ordering::Acquire) {
        let _ = stream.shutdown(Shutdown::Both);
        return Err(io::ErrorKind::Interrupted.into());
    }
    Ok(stream)
}

/// Reads one connection's request by `deadline`: `Some` (switched to
/// `WebSocket`) when it presents `expected_token`, else answered 403 and `None`.
fn handshake(
    mut tcp: TcpStream,
    expected_token: &str,
    cancelled: &AtomicBool,
    deadline: Instant,
) -> io::Result<Option<TcpStream>> {
    if cancelled.load(Ordering::Acquire) {
        let _ = tcp.shutdown(Shutdown::Both);
        return Ok(None);
    }
    tcp.set_nonblocking(false)?;
    tcp.set_nodelay(true)?;
    tcp.set_write_timeout(Some(HANDSHAKE_BUDGET))?;

    let req = read_http_request(&mut tcp, deadline)?;
    let Some((key, subprotocol)) = validate_handshake(&req, expected_token) else {
        let _ = tcp.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        let _ = tcp.flush();
        let _ = tcp.shutdown(Shutdown::Both);
        return Ok(None);
    };

    let accept = compute_accept_key(&key);
    let mut resp = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n"
    );
    if let Some(proto) = subprotocol {
        use std::fmt::Write as _;
        let _ = write!(&mut resp, "Sec-WebSocket-Protocol: {proto}\r\n");
    }
    resp.push_str("\r\n");
    tcp.write_all(resp.as_bytes())?;
    tcp.flush()?;
    Ok(Some(tcp))
}

/// Relays the switched connection and the screen's socket until either ends.
fn bridge(
    tcp: TcpStream,
    unix: UnixStream,
    cancelled: &Arc<AtomicBool>,
    lease_start: Option<LeaseStart>,
) -> io::Result<()> {
    let _lease = lease_start.map(|start| start());

    tcp.set_read_timeout(None)?;
    tcp.set_write_timeout(None)?;

    let mut tcp_reader = tcp.try_clone()?;
    let tcp_writer = Arc::new(Mutex::new(tcp));
    let mut unix_reader = unix.try_clone()?;
    let mut unix_writer = unix;

    // Thread A: Unix (Xvnc) -> WebSocket binary frames.
    let writer_for_unix = Arc::clone(&tcp_writer);
    let cancel_for_unix = Arc::clone(cancelled);
    let unix_to_ws = thread::spawn(move || {
        let mut buf = vec![0u8; READ_CHUNK];
        while !cancel_for_unix.load(Ordering::Acquire) {
            match unix_reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if cancel_for_unix.load(Ordering::Acquire) {
                        break;
                    }
                    let Ok(mut w) = writer_for_unix.lock() else {
                        break;
                    };
                    if write_ws_frame(&mut w, 0x2, &buf[..n]).is_err() {
                        break;
                    }
                }
            }
        }
        if let Ok(mut w) = writer_for_unix.lock() {
            let _ = write_ws_frame(&mut w, 0x8, &[]);
            let _ = w.shutdown(Shutdown::Both);
        }
    });

    // Thread B (current): WebSocket frames -> Unix (Xvnc).
    let mut payload = Vec::new();
    while !cancelled.load(Ordering::Acquire)
        && let Ok(Some((opcode, data))) = read_ws_frame(&mut tcp_reader, &mut payload)
    {
        match opcode {
            0x0 | 0x2 => {
                if unix_writer.write_all(data).is_err() {
                    break;
                }
            }
            0x9 => {
                if let Ok(mut w) = tcp_writer.lock()
                    && write_ws_frame(&mut w, 0xA, data).is_err()
                {
                    break;
                }
            }
            0xA => {}   // Pong
            _ => break, // Close or unsupported opcode
        }
    }
    let _ = unix_writer.shutdown(Shutdown::Both);
    if let Ok(w) = tcp_writer.lock() {
        let _ = w.shutdown(Shutdown::Both);
    }
    let _ = unix_to_ws.join();
    Ok(())
}

#[cfg(test)]
#[path = "browser_ws_tests.rs"]
mod tests;
