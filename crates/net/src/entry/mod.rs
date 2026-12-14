//! Entry hops: fail-closed first hop before the profile's exit proxy (`Entry -> Exit`),
//! so the exit proxy provider never sees the user's real IP when enabled (ADR 0029).

pub(crate) mod dns_wire;
mod proxy;
mod wg;
mod wg_streams;

use std::path::PathBuf;
use std::sync::Arc;

use crate::exit::{Auth, ExitError, Names, Proxy, Target, Upstream};
use crate::wg::WgConfig;

pub use wg::WgClient;

/// HTTP or SOCKS5 proxy used as the first (entry) hop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryProxy {
    Http(Proxy),
    Socks5(Proxy),
}

impl EntryProxy {
    pub(crate) const fn proxy(&self) -> &Proxy {
        match self {
            Self::Http(p) | Self::Socks5(p) => p,
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::Http(p) => format!("http {}:{}", p.host(), p.port()),
            Self::Socks5(p) => format!("socks5 {}:{}", p.host(), p.port()),
        }
    }
}

/// Optional first hop hiding the host's IP from the exit proxy provider.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Entry {
    /// Disabled (default): connect straight to the exit with zero overhead.
    #[default]
    Direct,
    /// HTTP or SOCKS5 entry proxy (Tor is `Entry::tor(...)`, i.e. SOCKS5 on 127.0.0.1).
    Proxy(EntryProxy),
    /// Local Unix domain socket speaking SOCKS5 (for `ssh -N -D <sock>`).
    UnixSocks5(PathBuf),
    /// Userspace WireGuard tunnel carrying TCP to the exit proxy (DNS resolved inside WG).
    WireGuard(Box<WgConfig>),
}

impl Entry {
    pub fn http(proxy: Proxy) -> Self {
        Self::Proxy(EntryProxy::Http(proxy))
    }

    pub fn socks5(proxy: Proxy) -> Self {
        Self::Proxy(EntryProxy::Socks5(proxy))
    }

    /// Tor entry hop: plain SOCKS5 to `127.0.0.1:<port>` with `Names::Proxy` and
    /// optional per-profile stream-isolation credentials.
    pub fn tor(port: u16, isolation: Option<Auth>) -> Result<Self, ExitError> {
        Ok(Self::socks5(
            Proxy::new("127.0.0.1", port, isolation)?.names(Names::Proxy),
        ))
    }

    pub const fn is_direct(&self) -> bool {
        matches!(self, Self::Direct)
    }

    /// Safe label for logs; never contains credentials or keys.
    pub fn label(&self) -> String {
        match self {
            Self::Direct => "direct".into(),
            Self::Proxy(p) => p.label(),
            Self::UnixSocks5(_) => "ssh".into(),
            Self::WireGuard(w) => w.label(),
        }
    }
}

/// Runtime state for an [`Entry`] shared across all guest connections of a VM.
#[derive(Debug)]
pub(crate) enum EntryRuntime {
    Direct,
    Proxy(EntryProxy),
    UnixSocks5(PathBuf),
    WireGuard(Arc<WgClient>),
}

impl EntryRuntime {
    pub(crate) fn new(entry: &Entry) -> Self {
        match entry {
            Entry::Direct => Self::Direct,
            Entry::Proxy(p) => Self::Proxy(p.clone()),
            Entry::UnixSocks5(path) => Self::UnixSocks5(path.clone()),
            Entry::WireGuard(cfg) => Self::WireGuard(Arc::new(WgClient::from_config((**cfg).clone()))),
        }
    }

    pub(crate) const fn is_direct(&self) -> bool {
        matches!(self, Self::Direct)
    }

    /// Opens a TCP byte stream to `target` strictly through the entry hop.
    /// Never calls direct `TcpStream::connect` to `target` and never resolves
    /// `target`'s hostname via host DNS.
    pub(crate) async fn connect_tcp(&self, target: &Target) -> Result<Upstream, ExitError> {
        self.connect_tcp_inner(target, false).await
    }

    /// Like [`Self::connect_tcp`] for `Exit::System`: when the entry hop is a
    /// local [`EntryProxy`], refuses `Host::Ip` targets on the host or its
    /// networks before sending the proxy handshake (matching `Proxy::dial`).
    pub(crate) async fn connect_tcp_for_system(&self, target: &Target) -> Result<Upstream, ExitError> {
        self.connect_tcp_inner(target, true).await
    }

    async fn connect_tcp_inner(
        &self,
        target: &Target,
        check_local_target: bool,
    ) -> Result<Upstream, ExitError> {
        match self {
            Self::Direct => Err(ExitError::Refused(crate::why::Why::IncompatibleEntry)),
            Self::Proxy(p) => proxy::connect_proxy(p, target, check_local_target).await,
            Self::UnixSocks5(path) => proxy::connect_unix_socks5(path, target).await,
            Self::WireGuard(wg) => wg.connect_tcp(target).await,
        }
    }

    /// Probes the entry hop itself before attempting to reach the exit proxy.
    pub(crate) async fn probe(&self) -> Option<Result<(), ExitError>> {
        match self {
            Self::Direct => None,
            Self::Proxy(p) => Some(proxy::probe_proxy(p).await),
            Self::UnixSocks5(path) => Some(proxy::probe_unix_socks5(path).await),
            Self::WireGuard(wg) => Some(wg.probe().await),
        }
    }
}
