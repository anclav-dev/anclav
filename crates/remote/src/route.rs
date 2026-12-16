//! A server's route (ADR 0019): a UNIX socket in the app's private run folder,
//! which ssh reaches through its `ProxyCommand`; each connection to it is opened
//! to the server through the route's proxy or WireGuard tunnel, with the route's
//! secrets held in this process only. When the route fails, the connection fails:
//! nothing ever tries the server directly. Which part failed is kept for the error.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use anclav_domain::{Credentials, Exit, Proxy, ProxyNames, ServerHop, WireGuard};
use anclav_net::{ExitError, Host, Target, Upstream, WgClient, WgConfig, WgKeys, Why};
use tokio::net::UnixListener;
use tokio::sync::oneshot;

use crate::agent::remove;

/// The last connection's failure: which part, and why.
type Failure = Arc<Mutex<Option<(ServerHop, String)>>>;

#[derive(Debug)]
pub struct Relay {
    socket: PathBuf,
    /// The route it was made for: another one needs another relay.
    route: Exit,
    /// The server endpoint this relay forwards to.
    host: String,
    port: u16,
    failure: Failure,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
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
    Proxy(anclav_net::Exit),
    WireGuard(WgClient),
}

impl RouteDialer {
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
            Self::Proxy(exit) => exit.connect(target).await,
            Self::WireGuard(wg) => wg.connect_tcp(target).await,
        }
    }

    fn classify_error(&self, e: &ExitError) -> (ServerHop, String) {
        match self {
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

impl Relay {
    /// Listens on `socket` for connections to `host`:`port` through `route`.
    pub fn start(socket: &Path, route: &Exit, host: &str, port: u16) -> io::Result<Self> {
        let dialer = Arc::new(RouteDialer::from_route(route)?);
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
        let seen = failure.clone();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_io()
            .enable_time()
            .build()?;
        let thread = std::thread::Builder::new()
            .name("server-route".into())
            .spawn(move || runtime.block_on(serve(std_listener, dialer, target, seen, stopped)))?;
        Ok(Self {
            socket: socket.to_owned(),
            route: route.clone(),
            host: host.to_owned(),
            port,
            failure,
            stop: Some(stop),
            thread: Some(thread),
        })
    }

    pub fn serves(&self, route: &Exit, host: &str, port: u16) -> bool {
        &self.route == route && self.host == host && self.port == port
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
        let _ = remove(&self.socket);
    }
}

async fn serve(
    listener: std::os::unix::net::UnixListener,
    dialer: Arc<RouteDialer>,
    target: Target,
    failure: Failure,
    mut stopped: oneshot::Receiver<()>,
) {
    let Ok(listener) = UnixListener::from_std(listener) else {
        return;
    };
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
#[allow(clippy::unwrap_used, reason = "unit tests fail by panicking")]
mod tests {
    use super::*;

    const PRIVATE: &str = "yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=";
    const PUBLIC: &str = "xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=";

    fn sample_wg() -> Exit {
        let conf = format!(
            "[Interface]\nPrivateKey = {PRIVATE}\nAddress = 10.66.0.2/32\nDNS = 10.66.0.1\n\
             [Peer]\nPublicKey = {PUBLIC}\nEndpoint = 127.0.0.1:51820\nAllowedIPs = 0.0.0.0/0\n"
        );
        Exit::WireGuard(Box::new(WireGuard::from_conf(&conf).unwrap()))
    }

    #[test]
    fn dialer_classifies_route_vs_server_hops_for_proxy_and_wireguard() {
        let wg = RouteDialer::from_route(&sample_wg()).unwrap();
        let tunnel_detail = ExitError::EntryDown {
            why: Why::EntryTunnelDown,
            detail: Some("no answer".into()),
        };
        assert_eq!(
            wg.classify_error(&tunnel_detail),
            (ServerHop::Route, "the WireGuard tunnel: no answer".into())
        );
        let tunnel_timeout = ExitError::EntryDown {
            why: Why::EntryTimedOut,
            detail: None,
        };
        assert_eq!(
            wg.classify_error(&tunnel_timeout),
            (ServerHop::Route, "the WireGuard tunnel: timed out".into())
        );
        let tunnel_down = ExitError::EntryDown {
            why: Why::EntryTunnelDown,
            detail: None,
        };
        assert_eq!(
            wg.classify_error(&tunnel_down),
            (ServerHop::Route, "the WireGuard tunnel is down".into())
        );

        let target_unreachable = ExitError::Down {
            why: Why::ProxyUnreachable,
            detail: Some("refused".into()),
        };
        assert_eq!(
            wg.classify_error(&target_unreachable),
            (ServerHop::Server, "via WireGuard: cannot reach the server".into())
        );
        let target_timeout = ExitError::Down {
            why: Why::ProxyTimedOut,
            detail: None,
        };
        assert_eq!(
            wg.classify_error(&target_timeout),
            (
                ServerHop::Server,
                "via WireGuard: timed out reaching the server".into()
            )
        );
        for err in [
            &tunnel_detail,
            &tunnel_timeout,
            &tunnel_down,
            &target_unreachable,
            &target_timeout,
        ] {
            let (_, msg) = wg.classify_error(err);
            assert!(
                !msg.to_ascii_lowercase().contains("proxy") && !msg.to_ascii_lowercase().contains("entry"),
                "WireGuard server error must not leak proxy/entry wording: {msg}"
            );
        }

        let proxy_exit: Exit = "socks5://127.0.0.1:1080".parse().unwrap();
        let proxy = RouteDialer::from_route(&proxy_exit).unwrap();
        let (hop, msg) = proxy.classify_error(&target_unreachable);
        assert_eq!(hop, ServerHop::Route);
        assert!(msg.starts_with("the proxy: "), "{msg}");

        let refused = ExitError::Answered(anclav_net::ProxyAnswer::Socks5(5));
        let (hop, msg) = proxy.classify_error(&refused);
        assert_eq!(hop, ServerHop::Server);
        assert!(msg.starts_with("the proxy: "), "{msg}");
    }

    #[tokio::test]
    async fn wireguard_dialer_rejects_ipv6_literals_cleanly() {
        let dialer = RouteDialer::from_route(&sample_wg()).unwrap();
        for host in ["fe80::1", "::1", "[2001:db8::1]"] {
            let target = Target {
                host: Host::Name(host.into()),
                port: 22,
            };
            let err = dialer.connect(&target).await.unwrap_err();
            assert_eq!(err.why(), Why::NoAddress, "{host}: {err}");
            let (hop, msg) = dialer.classify_error(&err);
            assert_eq!(hop, ServerHop::Server);
            assert!(msg.starts_with("via WireGuard: "), "{msg}");
        }
    }
}
