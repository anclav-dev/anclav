//! A proxy exit (HTTP or SOCKS5) or entry hop: where it is, its login, and who
//! resolves the guest's names through it.

use std::fmt;
use std::net::Ipv4Addr;

use tokio::net::TcpStream;
use zeroize::{Zeroize, ZeroizeOnDrop};

use super::{ExitError, Host, PROXY_CONNECT_TIMEOUT, Target};
use crate::guard::{Far, Guard, Open};
use crate::why::Why;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proxy {
    host: String,
    port: u16,
    auth: Option<Auth>,
    names: Names,
    /// Where the proxy's far end is, when that is known rather than read off the
    /// address it answers on (a Tor client's port is on this computer, its far end
    /// is the Tor network).
    far: Option<Far>,
}

/// Who resolves the guest's names for a proxy.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Names {
    /// The proxy (the default): the host never looks a name up. For a proxy on
    /// this computer or its network the name is first looked up through the proxy
    /// itself and refused when any answer is (ADR 0035).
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
            far: None,
        })
    }

    #[must_use]
    pub fn names(self, names: Names) -> Self {
        Self { names, ..self }
    }

    /// A proxy whose far end is known to be elsewhere whatever address it answers
    /// on (the Tor client's port).
    #[must_use]
    pub(crate) fn elsewhere(self) -> Self {
        Self {
            far: Some(Far::Elsewhere),
            ..self
        }
    }

    /// Tests stand in for a remote proxy with one on this computer.
    #[cfg(feature = "test-peer")]
    #[must_use]
    pub fn as_if_remote(self) -> Self {
        self.elsewhere()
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

    /// Where the proxy's far end is, when that is known rather than read off its
    /// addresses (`Guard::far_of`).
    pub(crate) const fn known_far(&self) -> Option<Far> {
        self.far
    }

    /// Who resolves the guest's names through this proxy.
    pub(crate) const fn resolver(&self) -> Names {
        self.names
    }

    /// Where the far end of this proxy is when it is reached through an entry hop:
    /// judged by the proxy's own address, never by the entry's kind (the entry only
    /// carries a connection to that address). Ours when the address is one only a
    /// network of the person's reaches: private, loopback or local (an address or a
    /// name), on this computer's networks, or the entry server's own (`entry_server`).
    pub(crate) fn far_behind(&self, entry_server: &[std::net::IpAddr]) -> Far {
        let ours = match self.host.parse::<std::net::IpAddr>() {
            Ok(ip) => {
                crate::policy::check_ip(ip).is_some()
                    || super::resolve::is_local(ip, &super::resolve::host_networks())
                    || entry_server.contains(&ip)
            }
            Err(_) => crate::policy::check_name_for_exit(&self.host.to_ascii_lowercase(), false).is_some(),
        };
        if ours || self.far == Some(Far::Ours) {
            Far::Ours
        } else {
            Far::Elsewhere
        }
    }

    pub(super) async fn reach(&self) -> Result<TcpStream, ExitError> {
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

    /// Connects to the proxy and settles what to ask it for (`resolve::route`):
    /// `open` reaches a resolver through this same proxy when a name has to be
    /// looked up through it first. A proxy of ours here is a proxy client on this
    /// computer or its network: it keeps the guest's checked names.
    pub(super) async fn dial(
        &self,
        target: &Target,
        guard: &Guard,
        open: Open<'_>,
    ) -> Result<(TcpStream, Target), ExitError> {
        let s = self.reach().await?;
        s.set_nodelay(true)?;
        let screen = guard
            .screen_known(guard.far_of(self, Some(s.peer_addr()?.ip())).await)
            .await
            .keeping_names();
        let target =
            super::resolve::route(target, self.names, &screen, super::resolve::lookup, |name, v6| {
                guard.lookup(name, open, v6)
            })
            .await?;
        Ok((s, target))
    }
}
