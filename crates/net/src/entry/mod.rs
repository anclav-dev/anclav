//! Entry hops: fail-closed first hop before the profile's exit proxy (`Entry -> Exit`),
//! so the exit proxy provider never sees the user's real IP when enabled (ADR 0029).

pub(crate) mod dns_wire;
mod proxy;
mod wg;
mod wg_streams;

use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Arc;

use crate::exit::{Auth, ExitError, Names, Proxy, Target, Upstream, resolve};
use crate::guard::{Far, Guard, Open, opened};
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
    /// Local Unix domain socket speaking SOCKS5 (for `ssh -N -D <sock>`) to the
    /// person's SSH server, whose own addresses (`server`, when known up front)
    /// the guest may never reach through it (ADR 0035).
    UnixSocks5 { socket: PathBuf, server: Vec<IpAddr> },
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
    /// optional per-profile stream-isolation credentials. Its port is on this
    /// computer, its far end is the Tor network.
    pub fn tor(port: u16, isolation: Option<Auth>) -> Result<Self, ExitError> {
        Ok(Self::socks5(
            Proxy::new("127.0.0.1", port, isolation)?
                .names(Names::Proxy)
                .elsewhere(),
        ))
    }

    pub const fn is_direct(&self) -> bool {
        matches!(self, Self::Direct)
    }

    /// The SSH-server entry's own addresses, known up front.
    pub(crate) fn server(&self) -> &[IpAddr] {
        match self {
            Self::UnixSocks5 { server, .. } => server,
            _ => &[],
        }
    }

    /// Safe label for logs; never contains credentials or keys.
    pub fn label(&self) -> String {
        match self {
            Self::Direct => "direct".into(),
            Self::Proxy(p) => p.label(),
            Self::UnixSocks5 { .. } => "ssh".into(),
            Self::WireGuard(w) => w.label(),
        }
    }
}

/// Runtime state for an [`Entry`] shared across all guest connections of a VM.
#[derive(Debug)]
pub(crate) enum EntryRuntime {
    Direct,
    Proxy(EntryProxy),
    UnixSocks5(PathBuf, Vec<IpAddr>),
    WireGuard(Arc<WgClient>),
}

impl EntryRuntime {
    pub(crate) fn new(entry: &Entry) -> Self {
        match entry {
            Entry::Direct => Self::Direct,
            Entry::Proxy(p) => Self::Proxy(p.clone()),
            Entry::UnixSocks5 { socket, server } => Self::UnixSocks5(socket.clone(), server.clone()),
            Entry::WireGuard(cfg) => Self::WireGuard(Arc::new(WgClient::from_config((**cfg).clone()))),
        }
    }

    pub(crate) const fn is_direct(&self) -> bool {
        matches!(self, Self::Direct)
    }

    /// The SSH-server entry's own addresses, known up front.
    pub(crate) fn server(&self) -> &[IpAddr] {
        match self {
            Self::UnixSocks5(_, server) => server,
            _ => &[],
        }
    }

    /// Opens a TCP byte stream to `target` strictly through the entry hop.
    /// Never calls direct `TcpStream::connect` to `target` and never resolves
    /// `target`'s hostname via host DNS.
    pub(crate) async fn connect_tcp(&self, target: &Target) -> Result<Upstream, ExitError> {
        match self {
            Self::Direct => Err(ExitError::Refused(crate::why::Why::IncompatibleEntry)),
            Self::Proxy(p) => proxy::connect_proxy(p, target).await,
            Self::UnixSocks5(path, _) => proxy::connect_unix_socks5(path, target).await,
            Self::WireGuard(wg) => wg.connect_tcp(target).await,
        }
    }

    /// Where this hop's far end is: the person's SSH server is ours; a proxy is
    /// ours when it is on this computer or its network; a WireGuard tunnel leads
    /// elsewhere (its own resolver's answers are checked inside it).
    pub(crate) async fn far(&self, guard: &Guard) -> Far {
        match self {
            Self::Proxy(p) => guard.far_of(p.proxy(), None).await,
            Self::UnixSocks5(..) => Far::Ours,
            Self::Direct | Self::WireGuard(_) => Far::Elsewhere,
        }
    }

    /// Opens a stream to `target` for `Exit::System` behind this hop, where the
    /// entry hop is the far end, under `guard`'s rule (ADR 0035): a guest's name is
    /// looked up through a far end of ours and every answer checked; a proxy client
    /// on this computer or its network then gets the name (its domain rules
    /// apply), the person's SSH server the checked address. A WireGuard tunnel's
    /// own answer is checked inside it.
    pub(crate) async fn connect_guest(&self, target: &Target, guard: &Guard) -> Result<Upstream, ExitError> {
        let screen = match self {
            Self::Direct => return Err(ExitError::Refused(crate::why::Why::IncompatibleEntry)),
            Self::WireGuard(wg) => return wg.connect_guest(target).await,
            Self::Proxy(_) => guard.screen_known(self.far(guard).await).await.keeping_names(),
            Self::UnixSocks5(..) => guard.screen_known(Far::Ours).await,
        };
        let open: Open<'_> = &|t: Target| opened(async move { self.connect_tcp(&t).await });
        let target = resolve::route(target, Names::Proxy, &screen, resolve::lookup, |name, v6| {
            guard.lookup(name, open, v6)
        })
        .await?;
        self.connect_tcp(&target).await
    }

    /// Probes the entry hop itself before attempting to reach the exit proxy.
    pub(crate) async fn probe(&self) -> Option<Result<(), ExitError>> {
        match self {
            Self::Direct => None,
            Self::Proxy(p) => Some(proxy::probe_proxy(p).await),
            Self::UnixSocks5(path, _) => Some(proxy::probe_unix_socks5(path).await),
            Self::WireGuard(wg) => Some(wg.probe().await),
        }
    }
}
