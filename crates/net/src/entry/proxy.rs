//! Proxy and Unix-socket SOCKS5 entry hops (HTTP, SOCKS5, Tor, SSH `-D <sock>`).
//!
//! Strict fail-closed: errors connecting to or authenticating with the entry hop
//! become `ExitError::EntryDown` (hop = `Entry`); errors where the entry hop
//! reports that it could not reach the exit target become `ExitError::Down`
//! (hop = `Exit`). Never falls back to a direct connection.

use std::os::fd::AsFd;
use std::path::Path;

use tokio::net::{TcpStream, UnixStream};

use super::EntryProxy;
use crate::exit::{ExitError, PROXY_CONNECT_TIMEOUT, Target, Upstream, http, socks5};
use crate::why::Why;

/// Maps an entry proxy handshake failure to the right hop:
/// - auth failure -> Entry down (`EntryLoginRefused`)
/// - proxy answered with refusal/unreachable for the exit target -> Exit down (`ProxyUnreachable`)
/// - broken stream / protocol error -> Entry down (`EntryUnreachable`)
fn map_proxy_handshake_err(err: ExitError) -> ExitError {
    match err {
        ExitError::Down {
            why: Why::ProxyLoginRefused | Why::ProxyWantsLogin,
            detail,
        } => ExitError::EntryDown {
            why: Why::EntryLoginRefused,
            detail,
        },
        ExitError::Answered(ans) => ExitError::Down {
            why: Why::ProxyUnreachable,
            detail: Some(ans.to_string()),
        },
        ExitError::EntryDown { why, detail } => ExitError::EntryDown { why, detail },
        other => ExitError::EntryDown {
            why: Why::EntryUnreachable,
            detail: Some(other.to_string()),
        },
    }
}

/// Maps a local Unix SOCKS5 (SSH `-D`) handshake failure to the right hop.
fn map_unix_handshake_err(err: ExitError) -> ExitError {
    match err {
        ExitError::Answered(ans) => ExitError::Down {
            why: Why::ProxyUnreachable,
            detail: Some(ans.to_string()),
        },
        ExitError::EntryDown { why, detail } => ExitError::EntryDown { why, detail },
        other => ExitError::EntryDown {
            why: Why::EntrySshDown,
            detail: Some(other.to_string()),
        },
    }
}

/// Connects to the entry proxy's own TCP socket (bounded by timeout).
async fn reach_proxy(entry: &EntryProxy) -> Result<TcpStream, ExitError> {
    let p = entry.proxy();
    match tokio::time::timeout(PROXY_CONNECT_TIMEOUT, TcpStream::connect((p.host(), p.port()))).await {
        Ok(Ok(s)) => Ok(s),
        Ok(Err(e)) => Err(ExitError::EntryDown {
            why: Why::EntryUnreachable,
            detail: Some(e.to_string()),
        }),
        Err(_) => Err(ExitError::entry_down(Why::EntryTimedOut)),
    }
}

/// Opens a TCP stream to `target` (the exit proxy or destination) through `entry`.
/// Names are passed untouched to the entry proxy (zero host DNS lookup).
/// When `check_local_target` is true (`Exit::System`), checks `Host::Ip` targets
/// against the host's networks if the connected proxy peer is local.
pub(super) async fn connect_proxy(
    entry: &EntryProxy,
    target: &Target,
    check_local_target: bool,
) -> Result<Upstream, ExitError> {
    let s = reach_proxy(entry).await?;
    let _ = s.set_nodelay(true);
    if check_local_target {
        let peer = s.peer_addr().map_err(|e| ExitError::EntryDown {
            why: Why::EntryUnreachable,
            detail: Some(e.to_string()),
        })?;
        crate::exit::check_local_proxy_target(peer.ip(), target)?;
    }
    let socket = s.as_fd().try_clone_to_owned().map_err(|e| ExitError::EntryDown {
        why: Why::EntryUnreachable,
        detail: Some(e.to_string()),
    })?;
    match entry {
        EntryProxy::Http(p) => {
            let io = tokio::time::timeout(PROXY_CONNECT_TIMEOUT, http::handshake(s, target, p.auth()))
                .await
                .map_err(|_| ExitError::entry_down(Why::EntryTimedOut))?
                .map_err(map_proxy_handshake_err)?;
            Ok(Upstream::over(io, socket))
        }
        EntryProxy::Socks5(p) => {
            let io = tokio::time::timeout(PROXY_CONNECT_TIMEOUT, socks5::handshake(s, target, p.auth()))
                .await
                .map_err(|_| ExitError::entry_down(Why::EntryTimedOut))?
                .map_err(map_proxy_handshake_err)?;
            Ok(Upstream::over(io, socket))
        }
    }
}

/// Probes whether the entry proxy accepts TCP connections (no target request).
pub(super) async fn probe_proxy(entry: &EntryProxy) -> Result<(), ExitError> {
    let _ = reach_proxy(entry).await?;
    Ok(())
}

/// Connects to a local Unix domain socket speaking SOCKS5 (e.g. `ssh -N -D <sock>`).
/// Names go as `ATYP_NAME` so the remote SSH server resolves the exit proxy host.
pub(super) async fn connect_unix_socks5(path: &Path, target: &Target) -> Result<Upstream, ExitError> {
    let s = match tokio::time::timeout(PROXY_CONNECT_TIMEOUT, UnixStream::connect(path)).await {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => {
            return Err(ExitError::EntryDown {
                why: Why::EntrySshDown,
                detail: Some(e.to_string()),
            });
        }
        Err(_) => return Err(ExitError::entry_down(Why::EntryTimedOut)),
    };
    let io = tokio::time::timeout(PROXY_CONNECT_TIMEOUT, socks5::handshake(s, target, None))
        .await
        .map_err(|_| ExitError::entry_down(Why::EntryTimedOut))?
        .map_err(map_unix_handshake_err)?;
    Ok(Upstream {
        io: Box::new(io),
        socket: None,
    })
}

/// Probes whether the local SSH SOCKS5 Unix socket is accepting connections.
pub(super) async fn probe_unix_socks5(path: &Path) -> Result<(), ExitError> {
    match tokio::time::timeout(PROXY_CONNECT_TIMEOUT, UnixStream::connect(path)).await {
        Ok(Ok(_)) => Ok(()),
        Ok(Err(e)) => Err(ExitError::EntryDown {
            why: Why::EntrySshDown,
            detail: Some(e.to_string()),
        }),
        Err(_) => Err(ExitError::entry_down(Why::EntryTimedOut)),
    }
}
