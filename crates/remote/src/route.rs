//! A server's route (ADR 0019): a UNIX socket in the app's private run folder,
//! which ssh reaches through its `ProxyCommand`; each connection to it is opened
//! to the server through the route's proxy, WireGuard tunnel, the app's own Tor
//! client or another of the person's servers (`route_jump`), with the route's
//! secrets held in this process only. When the route fails, the connection fails:
//! nothing ever tries the server directly. Which part failed is kept for the error.

use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use anclav_domain::{Credentials, Exit, Proxy, ProxyNames, ServerHop, ServerId, WireGuard};
use anclav_net::{
    ExitError, Host, TOR_BOOTSTRAP_TIMEOUT, Target, TorConfig, TorExit, Upstream, WgClient, WgConfig, WgKeys,
    Why,
};
use tokio::net::UnixListener;
use tokio::sync::oneshot;

use crate::agent::remove;
use crate::command::Call;
use crate::route_jump;

/// How a server is reached, as a relay is made for it: another key needs
/// another relay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RouteKey {
    /// No route of its own: only a machine's server link dials such a server
    /// itself (so a later route cuts what it carried).
    Direct,
    /// A proxy, a WireGuard tunnel or the app's Tor client, with its secrets.
    Exit(Exit),
    /// Another of the person's servers (`id`); its `ssh -W` is built afresh
    /// at every connection from that server as kept then (`JumpCall`).
    Via { id: ServerId },
}

/// How a server's running connection was opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum OpenedWith {
    Directly,
    Route(RouteKey),
}

impl OpenedWith {
    pub(crate) fn of(key: Option<&RouteKey>) -> Self {
        key.map_or(Self::Directly, |k| Self::Route(k.clone()))
    }
}

/// Builds the `ssh -W` call to the server gone through, from the store, at each
/// connection: a route it took since is always the one used, and one that
/// cannot be built (the server gone, or now itself going through another)
/// fails the connection.
#[derive(Clone)]
pub(crate) struct JumpCall(pub(crate) Arc<dyn Fn() -> io::Result<Call> + Send + Sync>);

impl std::fmt::Debug for JumpCall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("JumpCall")
    }
}

/// The last connection's failure: which part, and why.
type Failure = Arc<Mutex<Option<(ServerHop, String)>>>;

#[derive(Debug)]
pub struct Relay {
    socket: PathBuf,
    /// The route it was made for: another one needs another relay.
    route: RouteKey,
    /// The server endpoint this relay forwards to.
    host: String,
    port: u16,
    failure: Failure,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
    /// Another relay listens at its socket now: it is not removed.
    replaced: bool,
}

/// The guest exits' proxy as the network's (the same rule as the VMM's).
fn net_proxy(p: &Proxy) -> io::Result<anclav_net::Proxy> {
    let auth = p.auth().map(|Credentials { user, password }| anclav_net::Auth {
        user: user.clone(),
        password: password.clone(),
    });
    let names = match p.names() {
        ProxyNames::Proxy => anclav_net::Names::Proxy,
        ProxyNames::Host => anclav_net::Names::Host,
    };
    Ok(anclav_net::Proxy::new(p.host(), p.port(), auth)
        .map_err(io::Error::other)?
        .names(names))
}

/// The guest exits' WireGuard settings as the network's (the same rule as the VMM's).
fn net_wireguard(w: &WireGuard) -> io::Result<WgConfig> {
    let keys = WgKeys {
        private_key: w.private_key.bytes(),
        peer_public_key: w.peer_public_key.bytes(),
        preshared_key: w.preshared_key.as_ref().map(anclav_domain::WgKey::bytes),
    };
    WgConfig::new(
        keys,
        w.address.addr,
        w.dns_or_default(),
        w.mtu(),
        (w.endpoint.host.clone(), w.endpoint.port),
        w.allowed_ips.iter().map(|n| (n.addr, n.prefix)).collect(),
        w.keepalive_s,
    )
    .map_err(io::Error::other)
}

#[derive(Debug)]
pub(crate) enum RouteDialer {
    /// The server itself, from this computer (a server kept «directly»).
    Direct,
    Proxy(anclav_net::Exit),
    WireGuard(WgClient),
    /// The app's own Tor client, its state in a folder of this server's.
    Tor(anclav_net::Exit),
    /// Another of the person's servers: its `ssh -W`, built at each connection.
    Via(JumpCall),
}

impl RouteDialer {
    /// The dialer for a route of the server's own (not through another server);
    /// the Tor client keeps its state in `tor_dir`.
    pub(crate) fn for_exit(route: &Exit, tor_dir: Option<&Path>) -> io::Result<Self> {
        match route {
            Exit::Tor(cfg) => {
                let tor_dir = tor_dir.ok_or_else(|| io::Error::other("no place for Tor's state here"))?;
                std::fs::DirBuilder::new()
                    .recursive(true)
                    .mode(0o700)
                    .create(tor_dir)?;
                Ok(Self::Tor(anclav_net::Exit::Tor(TorExit::new(TorConfig {
                    state_dir: tor_dir.join("state"),
                    cache_dir: tor_dir.join("cache"),
                    bridges: cfg.bridges.clone(),
                }))))
            }
            route => Self::from_route(route),
        }
    }

    pub(crate) fn from_route(route: &Exit) -> io::Result<Self> {
        match route {
            Exit::Http(p) => Ok(Self::Proxy(anclav_net::Exit::Http(net_proxy(p)?))),
            Exit::Socks5(p) => Ok(Self::Proxy(anclav_net::Exit::Socks5(net_proxy(p)?))),
            Exit::WireGuard(w) => Ok(Self::WireGuard(
                WgClient::new(net_wireguard(w)?).map_err(io::Error::other)?,
            )),
            Exit::None | Exit::System | Exit::Tor(_) | Exit::Ssh(_) => {
                Err(io::Error::other("not a routed server exit"))
            }
        }
    }

    pub(crate) async fn connect(&self, target: &Target) -> Result<Upstream, ExitError> {
        match self {
            Self::Direct => {
                let io = match &target.host {
                    Host::Ip(ip) => tokio::net::TcpStream::connect((*ip, target.port)).await,
                    Host::Name(name) => tokio::net::TcpStream::connect((name.as_str(), target.port)).await,
                }
                .map_err(|e| ExitError::Down {
                    why: Why::ProxyUnreachable,
                    detail: Some(e.to_string()),
                })?;
                Ok(Upstream {
                    io: Box::new(io),
                    socket: None,
                })
            }
            Self::Proxy(exit) | Self::Tor(exit) => exit.connect(target).await,
            Self::WireGuard(wg) => wg.connect_tcp(target).await,
            Self::Via(JumpCall(make)) => match make() {
                Ok(call) => route_jump::connect(&call).await,
                Err(e) => Err(ExitError::Down {
                    why: Why::ProxyUnreachable,
                    detail: Some(e.to_string()),
                }),
            },
        }
    }

    /// Readies what takes long before the first connection (Tor's first
    /// directory download), so ssh's own wait for the server is not spent on it.
    async fn warm(&self) {
        if let Self::Tor(exit) = self {
            let _ = exit.probe().await;
        }
    }

    fn classify_error(&self, e: &ExitError) -> (ServerHop, String) {
        match self {
            Self::Direct => (ServerHop::Server, format!("the server: {e}")),
            Self::Tor(_) => {
                let hop = if e.exit_down() {
                    ServerHop::Route
                } else {
                    ServerHop::Server
                };
                (hop, format!("through Tor: {e}"))
            }
            Self::Via(_) => route_jump::classify(e),
            Self::Proxy(_) => {
                // The proxy itself (unreachable, login refused) or what
                // it said of the server behind it.
                let hop = if e.exit_down() {
                    ServerHop::Route
                } else {
                    ServerHop::Server
                };
                (hop, format!("the proxy: {e}"))
            }
            Self::WireGuard(_) => match e {
                ExitError::EntryDown { detail: Some(d), .. } => {
                    (ServerHop::Route, format!("the WireGuard tunnel: {d}"))
                }
                ExitError::EntryDown {
                    why: Why::EntryTimedOut,
                    ..
                } => (ServerHop::Route, "the WireGuard tunnel: timed out".into()),
                ExitError::EntryDown { .. } => (ServerHop::Route, "the WireGuard tunnel is down".into()),
                ExitError::Down {
                    why: Why::ProxyUnreachable,
                    ..
                } => (ServerHop::Server, "via WireGuard: cannot reach the server".into()),
                ExitError::Down {
                    why: Why::ProxyTimedOut,
                    ..
                } => (
                    ServerHop::Server,
                    "via WireGuard: timed out reaching the server".into(),
                ),
                _ => (ServerHop::Server, format!("via WireGuard: {e}")),
            },
        }
    }
}

/// How long a relay waits for Tor to be ready before ssh is started anyway.
const WARM_WAIT: Duration = TOR_BOOTSTRAP_TIMEOUT.saturating_add(Duration::from_secs(5));

impl Relay {
    /// Listens on `socket` for connections to `host`:`port` through `dialer`,
    /// made for `key`. Returns once the route is ready to carry the first
    /// connection (Tor bootstrapped, or failed to).
    pub(crate) fn start(
        socket: &Path,
        key: RouteKey,
        dialer: RouteDialer,
        host: &str,
        port: u16,
    ) -> io::Result<Self> {
        let dialer = Arc::new(dialer);
        let target = Target {
            host: host
                .parse()
                .map_or_else(|_| Host::Name(host.to_owned()), Host::Ip),
            port,
        };
        remove(socket)?;
        let std_listener = std::os::unix::net::UnixListener::bind(socket)?;
        std_listener.set_nonblocking(true)?;
        let failure: Failure = Arc::default();
        let (stop, stopped) = oneshot::channel();
        let (ready, warmed) = std::sync::mpsc::channel();
        let seen = failure.clone();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_io()
            .enable_time()
            .build()?;
        let thread = std::thread::Builder::new()
            .name("server-route".into())
            .spawn(move || runtime.block_on(serve(std_listener, dialer, target, seen, stopped, ready)))?;
        let relay = Self {
            socket: socket.to_owned(),
            route: key,
            host: host.to_owned(),
            port,
            failure,
            stop: Some(stop),
            thread: Some(thread),
            replaced: false,
        };
        let _ = warmed.recv_timeout(WARM_WAIT);
        Ok(relay)
    }

    pub(crate) fn serves(&self, key: &RouteKey, host: &str, port: u16) -> bool {
        &self.route == key && self.host == host && self.port == port
    }

    /// What it was made for.
    pub(crate) fn key(&self) -> &RouteKey {
        &self.route
    }

    /// Whether it goes through server `id`.
    pub(crate) fn goes_through(&self, id: &ServerId) -> bool {
        matches!(&self.route, RouteKey::Via { id: via } if via == id)
    }

    /// Leaves its socket to the relay that listens there now.
    pub(crate) fn replaced(&mut self) {
        self.replaced = true;
    }

    /// Forgets what failed before, for the next attempt's own answer.
    pub fn clear(&self) {
        *self.failure.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// What failed since [`Relay::clear`], if anything did.
    pub fn failure(&self) -> Option<(ServerHop, String)> {
        self.failure
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        if !self.replaced {
            let _ = remove(&self.socket);
        }
    }
}

async fn serve(
    listener: std::os::unix::net::UnixListener,
    dialer: Arc<RouteDialer>,
    target: Target,
    failure: Failure,
    mut stopped: oneshot::Receiver<()>,
    ready: std::sync::mpsc::Sender<()>,
) {
    let Ok(listener) = UnixListener::from_std(listener) else {
        return;
    };
    tokio::select! {
        _ = &mut stopped => return,
        () = dialer.warm() => {}
    }
    let _ = ready.send(());
    loop {
        tokio::select! {
            _ = &mut stopped => return,
            accepted = listener.accept() => {
                let Ok((mut ssh, _)) = accepted else { continue };
                let (dialer, target, failure) = (dialer.clone(), target.clone(), failure.clone());
                tokio::spawn(async move {
                    match dialer.connect(&target).await {
                        Ok(mut up) => {
                            let _ = tokio::io::copy_bidirectional(&mut ssh, &mut up.io).await;
                        }
                        Err(e) => {
                            *failure.lock().unwrap_or_else(PoisonError::into_inner) =
                                Some(dialer.classify_error(&e));
                        }
                    }
                });
            }
        }
    }
}

#[cfg(test)]
#[path = "route_tests.rs"]
mod tests;
