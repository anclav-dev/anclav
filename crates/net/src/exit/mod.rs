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
mod resolve;
pub(crate) mod socks5;

use std::fmt;
use std::net::Ipv4Addr;
use std::os::fd::{AsFd, OwnedFd};

use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::entry::EntryRuntime;
use crate::why::Why;
pub use error::{ExitError, ProxyAnswer};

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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proxy {
    host: String,
    port: u16,
    auth: Option<Auth>,
    names: Names,
}

/// Who resolves the guest's names for a proxy.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Names {
    /// The proxy (the default): the host never looks a name up.
    #[default]
    Proxy,
    /// The host, which checks the address against the host's own networks first
    /// and gives the proxy the address.
    Host,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Auth {
    pub user: String,
    pub password: String,
}

impl Drop for Auth {
    fn drop(&mut self) {
        self.user.zeroize();
        self.password.zeroize();
    }
}

impl ZeroizeOnDrop for Auth {}

impl fmt::Debug for Auth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Auth")
            .field("user", &self.user)
            .field("password", &"***")
            .finish()
    }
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
            Host::Name(n) => write!(f, "{n}:{}", self.port),
            Host::Ip(ip) => write!(f, "{ip}:{}", self.port),
        }
    }
}

/// How long reaching a proxy may take before it counts as unreachable; under the
/// whole connection's limit, so a proxy that never answers is told as such.
pub(crate) const PROXY_CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

/// The longest host name, and the longest user or password SOCKS5 can carry.
const HOST_MAX: usize = 253;
const CREDENTIAL_MAX: usize = 255;

impl Proxy {
    /// The one place a proxy is checked; whoever builds an `Exit` goes through here.
    pub fn new(host: &str, port: u16, auth: Option<Auth>) -> Result<Self, ExitError> {
        let bad = |s: &str, max| s.is_empty() || s.len() > max || s.chars().any(char::is_control);
        if bad(host, HOST_MAX) || host.contains(char::is_whitespace) || port == 0 {
            return Err(ExitError::Proxy("bad proxy address".into()));
        }
        if auth
            .as_ref()
            .is_some_and(|a| bad(&a.user, CREDENTIAL_MAX) || bad(&a.password, CREDENTIAL_MAX))
        {
            return Err(ExitError::Proxy("bad proxy user name or password".into()));
        }
        Ok(Self {
            host: host.to_owned(),
            port,
            auth,
            names: Names::Proxy,
        })
    }

    #[must_use]
    pub fn names(self, names: Names) -> Self {
        Self { names, ..self }
    }

    pub(crate) fn host(&self) -> &str {
        &self.host
    }

    pub(crate) const fn port(&self) -> u16 {
        self.port
    }

    pub(crate) const fn auth(&self) -> Option<&Auth> {
        self.auth.as_ref()
    }

    /// The exit proxy's own address as a [`Target`] without touching host DNS.
    pub(crate) fn target(&self) -> Target {
        let host = self
            .host
            .parse::<Ipv4Addr>()
            .map_or_else(|_| Host::Name(self.host.clone()), Host::Ip);
        Target {
            host,
            port: self.port,
        }
    }
}

impl Exit {
    /// How the exit appears in the connection log: no credentials.
    pub fn label(&self) -> String {
        match self {
            Self::None => "none".into(),
            Self::System => "system".into(),
            Self::Http(p) => format!("http {}:{}", p.host, p.port),
            Self::Socks5(p) => format!("socks5 {}:{}", p.host, p.port),
            Self::WireGuard(w) => w.label(),
            Self::Tor(t) => t.label(),
        }
    }

    pub async fn connect(&self, target: &Target) -> Result<Upstream, ExitError> {
        self.connect_via(&EntryRuntime::Direct, target).await
    }

    /// Connects to `target` through `entry -> self`.
    /// Strict fail-closed: when `!entry.is_direct()`, never calls direct
    /// `TcpStream::connect` and never resolves hostnames via host DNS.
    pub(crate) async fn connect_via(
        &self,
        entry: &EntryRuntime,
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
                let s = direct::connect(target).await?;
                let socket = s.as_fd().try_clone_to_owned()?;
                Ok(Upstream::over(s, socket))
            }
            Self::System => {
                if let EntryRuntime::Proxy(ep) = entry
                    && let Ok(peer) = ep.proxy().host().parse::<std::net::IpAddr>()
                {
                    check_local_proxy_target(peer, target)?;
                }
                entry.connect_tcp_for_system(target).await
            }
            Self::Http(p) if entry.is_direct() => {
                let (s, t) = p.dial(target).await?;
                let socket = s.as_fd().try_clone_to_owned()?;
                Ok(Upstream::over(
                    http::handshake(s, &t, p.auth.as_ref()).await?,
                    socket,
                ))
            }
            Self::Socks5(p) if entry.is_direct() => {
                let (s, t) = p.dial(target).await?;
                let socket = s.as_fd().try_clone_to_owned()?;
                Ok(Upstream::over(
                    socks5::handshake(s, &t, p.auth.as_ref()).await?,
                    socket,
                ))
            }
            Self::Http(p) => {
                let up = entry.connect_tcp(&p.target()).await?;
                let io = http::handshake(up.io, target, p.auth.as_ref()).await?;
                Ok(Upstream {
                    io: Box::new(io),
                    socket: up.socket,
                })
            }
            Self::Socks5(p) => {
                let up = entry.connect_tcp(&p.target()).await?;
                let io = socks5::handshake(up.io, target, p.auth.as_ref()).await?;
                Ok(Upstream {
                    io: Box::new(io),
                    socket: up.socket,
                })
            }
            Self::Tor(t) if entry.is_direct() => t.connect(target).await,
            Self::Tor(_) => Err(ExitError::Refused(Why::IncompatibleEntry)),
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
            Self::WireGuard(_) | Self::Tor(_) => Some(Err(ExitError::Refused(Why::IncompatibleEntry))),
        }
    }
}

impl Proxy {
    async fn reach(&self) -> Result<TcpStream, ExitError> {
        match tokio::time::timeout(
            PROXY_CONNECT_TIMEOUT,
            TcpStream::connect((self.host.as_str(), self.port)),
        )
        .await
        {
            Ok(Ok(s)) => Ok(s),
            Ok(Err(e)) => Err(ExitError::Down {
                why: Why::ProxyUnreachable,
                detail: Some(e.to_string()),
            }),
            Err(_) => Err(ExitError::down(Why::ProxyTimedOut)),
        }
    }

    /// Connects to the proxy and settles what to ask it for (see `resolve::route`).
    async fn dial(&self, target: &Target) -> Result<(TcpStream, Target), ExitError> {
        let s = self.reach().await?;
        s.set_nodelay(true)?;
        let networks = resolve::host_networks();
        let local = resolve::is_local(s.peer_addr()?.ip(), &networks);
        let target = resolve::route(target, local, self.names, &networks, resolve::lookup).await?;
        Ok((s, target))
    }
}

/// Refuses a guest `Host::Ip` target aimed at the host or its networks when
/// `peer` is a local proxy (loopback or on a host interface), matching [`Proxy::dial`].
pub(crate) fn check_local_proxy_target(peer: std::net::IpAddr, target: &Target) -> Result<(), ExitError> {
    check_local_proxy_ip(peer, target, &resolve::host_networks())
}

fn check_local_proxy_ip(
    peer: std::net::IpAddr,
    target: &Target,
    networks: &[resolve::Network],
) -> Result<(), ExitError> {
    if let Host::Ip(ip) = target.host
        && resolve::is_local(peer, networks)
        && let Some(why) = resolve::check(ip, networks)
    {
        return Err(ExitError::Refused(Why::Policy(why)));
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
