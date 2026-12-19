//! Exits: how one connection of the guest leaves the host.
//!
//! The stack terminates each guest TCP connection and asks the profile's exit for a
//! byte stream to the same destination ([`Exit::connect`]). Every exit here is a
//! stream exit. A packet exit (`WireGuard`) fits behind the same call by running a
//! userspace TCP stack over its tunnel and returning one of its streams as the
//! [`Upstream`]; the guest side does not change.

mod direct;
mod error;
pub(crate) mod http;
pub(crate) mod lookup;
mod moves;
pub(crate) mod networks;
mod probe;
mod proxy;
pub(crate) mod resolve;
pub(crate) mod socks5;
mod ssh;

use std::fmt;
use std::net::Ipv4Addr;
use std::os::fd::{AsFd, OwnedFd};

use tokio::io::{AsyncRead, AsyncWrite};

use crate::entry::EntryRuntime;
use crate::guard::{Far, Guard, Open, opened};
use crate::why::Why;
pub use error::{ExitError, ProxyAnswer};
pub use probe::{ProxyProtocolProbe, probe_proxy_protocol};
pub use proxy::{Auth, Names, Proxy};
pub use ssh::SshSocks;

/// A connection through an exit, ready to carry the guest's bytes.
pub trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}

/// The stream, and the TCP socket under it (a second handle), through which a reset
/// of the guest's connection is passed on as a reset.
pub struct Upstream {
    pub io: Box<dyn Stream>,
    pub socket: Option<OwnedFd>,
}

impl fmt::Debug for Upstream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Upstream")
            .field("socket", &self.socket)
            .finish_non_exhaustive()
    }
}

impl Upstream {
    pub(crate) fn over(io: impl Stream + 'static, socket: OwnedFd) -> Self {
        Self {
            io: Box::new(io),
            socket: Some(socket),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Exit {
    /// No exit chosen: every connection is refused (and logged).
    None,
    /// Connect from the host itself.
    System,
    /// An HTTP proxy, tunnelling with CONNECT.
    Http(Proxy),
    /// A SOCKS5 proxy, given names rather than addresses.
    Socks5(Proxy),
    /// A WireGuard tunnel: a packet exit, which the stack sends packets through
    /// itself (`crate::wg`), never streams.
    WireGuard(Box<crate::wg::WgConfig>),
    /// An embedded Tor client (`arti-client`): all TCP streams and DNS resolution
    /// (including `.onion` v3) route strictly over Tor.
    Tor(crate::tor::TorExit),
    /// The person's own server, through the `ssh -D` tunnel's private socket.
    Ssh(SshSocks),
}

/// Where the guest wanted to go: a name (from the resolver) or an address it used
/// directly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Host {
    Name(String),
    Ip(Ipv4Addr),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub host: Host,
    pub port: u16,
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.host {
            Host::Name(n) if n.contains(':') && !n.starts_with('[') => {
                write!(f, "[{n}]:{}", self.port)
            }
            Host::Name(n) => write!(f, "{n}:{}", self.port),
            Host::Ip(ip) => write!(f, "{ip}:{}", self.port),
        }
    }
}

/// How long reaching a proxy may take before it counts as unreachable; under the
/// whole connection's limit, so a proxy that never answers is told as such.
pub(crate) const PROXY_CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

impl Exit {
    /// How the exit appears in the connection log: no credentials.
    pub fn label(&self) -> String {
        match self {
            Self::None => "none".into(),
            Self::System => "system".into(),
            Self::Http(p) => format!("http {}:{}", p.host(), p.port()),
            Self::Socks5(p) => format!("socks5 {}:{}", p.host(), p.port()),
            Self::WireGuard(w) => w.label(),
            Self::Tor(t) => t.label(),
            Self::Ssh(_) => "ssh".into(),
        }
    }

    pub async fn connect(&self, target: &Target) -> Result<Upstream, ExitError> {
        self.connect_via(&EntryRuntime::Direct, target).await
    }

    /// Connects to `target`, one of the app's own destinations (an address lookup, a
    /// reachability check), through `entry -> self`.
    pub(crate) async fn connect_via(
        &self,
        entry: &EntryRuntime,
        target: &Target,
    ) -> Result<Upstream, ExitError> {
        self.connect_guarded(entry, &Guard::default(), target).await
    }

    /// Connects to `target` through `entry -> self` under `guard`'s rule (ADR 0035).
    /// Strict fail-closed: when `!entry.is_direct()`, never calls direct
    /// `TcpStream::connect` and refuses `Names::Host` so host DNS never leaks around
    /// the active entry hop.
    pub(crate) async fn connect_guarded(
        &self,
        entry: &EntryRuntime,
        guard: &Guard,
        target: &Target,
    ) -> Result<Upstream, ExitError> {
        if let Host::Name(name) = &target.host
            && crate::policy::is_onion_name(name)
            && !matches!(self, Self::Tor(_))
        {
            return Err(ExitError::Refused(Why::Policy(
                crate::policy::Refusal::OnionRequiresTor,
            )));
        }
        match self {
            Self::None => Err(ExitError::Refused(Why::NoExit)),
            Self::WireGuard(_) => Err(ExitError::Refused(if entry.is_direct() {
                Why::PacketExit
            } else {
                Why::IncompatibleEntry
            })),
            Self::System if entry.is_direct() => {
                let s = direct::connect(target, &guard.screen_known(Far::Ours).await).await?;
                let socket = s.as_fd().try_clone_to_owned()?;
                Ok(Upstream::over(s, socket))
            }
            Self::System => entry.connect_guest(target, guard).await,
            Self::Http(p) | Self::Socks5(p) if entry.is_direct() => {
                let http = matches!(self, Self::Http(_));
                let open: Open<'_> = &|t| opened(hop(p, http, t));
                let (s, t) = p.dial(target, guard, open).await?;
                let socket = s.as_fd().try_clone_to_owned()?;
                Ok(if http {
                    Upstream::over(http::handshake(s, &t, p.auth()).await?, socket)
                } else {
                    Upstream::over(socks5::handshake(s, &t, p.auth()).await?, socket)
                })
            }
            Self::Http(p) | Self::Socks5(p) => {
                if p.resolver() == Names::Host {
                    return Err(ExitError::Refused(Why::IncompatibleEntry));
                }
                let http = matches!(self, Self::Http(_));
                let through_entry: Open<'_> = &|t: Target| opened(async move { entry.connect_tcp(&t).await });
                let far = match p.far_behind(entry.server()) {
                    Far::Elsewhere => guard.far_named(p, through_entry, entry.server()).await,
                    Far::Ours => Far::Ours,
                };
                let open: Open<'_> = &|t| opened(behind(entry, p, http, t));
                let screen = guard.screen_known(far).await;
                let t = resolve::route(target, p.resolver(), &screen, resolve::lookup, |name, v6| {
                    guard.lookup(name, open, v6)
                })
                .await?;
                behind(entry, p, http, t).await
            }
            Self::Ssh(s) if entry.is_direct() => s.connect(target, guard).await,
            Self::Tor(t) if entry.is_direct() => t.connect(target).await,
            Self::Tor(_) | Self::Ssh(_) => Err(ExitError::Refused(Why::IncompatibleEntry)),
        }
    }

    /// Whether a proxy can be reached at all: one connection, closed again, no
    /// request through it. None for exits without one to reach.
    pub async fn probe(&self) -> Option<Result<(), ExitError>> {
        self.probe_via(&EntryRuntime::Direct).await
    }

    /// Probes the entry hop first (when configured), then the exit proxy through it.
    pub(crate) async fn probe_via(&self, entry: &EntryRuntime) -> Option<Result<(), ExitError>> {
        match self {
            Self::None => None,
            Self::System | Self::WireGuard(_) if entry.is_direct() => None,
            Self::System => entry.probe().await,
            Self::Http(p) | Self::Socks5(p) if entry.is_direct() => Some(p.reach().await.map(drop)),
            Self::Http(p) | Self::Socks5(p) => {
                if let Some(Err(e)) = entry.probe().await {
                    return Some(Err(e));
                }
                Some(entry.connect_tcp(&p.target()).await.map(drop))
            }
            Self::Tor(t) if entry.is_direct() => Some(t.probe().await),
            Self::Ssh(s) if entry.is_direct() => Some(s.probe().await),
            Self::WireGuard(_) | Self::Tor(_) | Self::Ssh(_) => {
                Some(Err(ExitError::Refused(Why::IncompatibleEntry)))
            }
        }
    }
}

/// A connection to `target` through `entry -> p`.
async fn behind(entry: &EntryRuntime, p: &Proxy, http: bool, target: Target) -> Result<Upstream, ExitError> {
    let up = entry.connect_tcp(&p.target()).await?;
    let io: Box<dyn Stream> = if http {
        Box::new(http::handshake(up.io, &target, p.auth()).await?)
    } else {
        Box::new(socks5::handshake(up.io, &target, p.auth()).await?)
    };
    Ok(Upstream {
        io,
        socket: up.socket,
    })
}

/// A connection to `target` through the proxy `p` straight from the host.
async fn hop(p: &Proxy, http: bool, target: Target) -> Result<Upstream, ExitError> {
    let s = p.reach().await?;
    s.set_nodelay(true)?;
    let socket = s.as_fd().try_clone_to_owned()?;
    Ok(if http {
        Upstream::over(http::handshake(s, &target, p.auth()).await?, socket)
    } else {
        Upstream::over(socks5::handshake(s, &target, p.auth()).await?, socket)
    })
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
#[path = "far_tests.rs"]
mod far_tests;

#[cfg(test)]
#[path = "far_hop_tests.rs"]
mod far_hop_tests;

#[cfg(test)]
mod entry_host_dns_tests {
    use super::*;

    #[tokio::test]
    async fn active_entry_hop_refuses_host_dns_on_proxy_exit() {
        let entry = EntryRuntime::new(&crate::entry::Entry::socks5(
            Proxy::new("127.0.0.1", 1080, None).unwrap(),
        ));
        let guard = Guard::guest(false);
        let target = Target {
            host: Host::Name("example.com".into()),
            port: 443,
        };
        let http = Exit::Http(Proxy::new("203.0.113.10", 8080, None).unwrap().names(Names::Host));
        let socks = Exit::Socks5(Proxy::new("203.0.113.10", 1080, None).unwrap().names(Names::Host));
        for exit in [http, socks] {
            let err = exit.connect_guarded(&entry, &guard, &target).await.unwrap_err();
            assert!(
                matches!(err, ExitError::Refused(Why::IncompatibleEntry)),
                "expected IncompatibleEntry refusal, got {err:?}"
            );
        }
    }
}
