//! The person's own model servers on this computer or its network (ADR 0016).
//! Nothing of the host is reachable from the guest ([`crate::policy`]), except what
//! a profile opened on purpose: one address and port per route. The guest finds a
//! route by its name, which the resolver here answers with the gateway's address
//! (behind a tunnel too), and connects to the gateway at the route's port; the
//! stack then connects to the route's address from the host, not through the exit.

use std::net::{Ipv4Addr, SocketAddr};
use std::os::fd::AsFd;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use tokio::net::TcpStream;

use crate::exit::{ExitError, Upstream};

/// A server on the host's side the guest may reach.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalRoute {
    /// The name the guest looks up (lower case, as DNS asks).
    pub name: String,
    /// The gateway's port the guest connects to; the server's own port too.
    pub port: u16,
    pub to: SocketAddr,
}

/// The routes of a running machine, changed while it runs.
#[derive(Debug, Clone, Default)]
pub struct LocalRoutes(Arc<RwLock<Vec<LocalRoute>>>);

/// Connecting to a server on the host's side takes no longer than this.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

impl LocalRoutes {
    pub fn new(routes: Vec<LocalRoute>) -> Self {
        Self(Arc::new(RwLock::new(routes)))
    }

    /// The routes from now on; connections already open stay.
    pub fn set(&self, routes: Vec<LocalRoute>) {
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = routes;
    }

    fn find(&self, pick: impl Fn(&LocalRoute) -> bool) -> Option<LocalRoute> {
        self.0
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|r| pick(r))
            .cloned()
    }

    /// Whether `name` is a route's: the resolver answers it with `gateway`.
    pub(crate) fn answers(&self, name: &str) -> bool {
        self.find(|r| r.name == name).is_some()
    }

    /// The route a connection to the gateway at `port` takes.
    pub(crate) fn at(&self, gateway: Ipv4Addr, dst: Ipv4Addr, port: u16) -> Option<LocalRoute> {
        (dst == gateway).then(|| self.find(|r| r.port == port)).flatten()
    }
}

/// Connects to a route's server from the host.
pub(crate) async fn connect(to: SocketAddr) -> Result<Upstream, ExitError> {
    let s = tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(to))
        .await
        .map_err(|_| ExitError::Connect(std::io::ErrorKind::TimedOut.into()))??;
    s.set_nodelay(true)?;
    let socket = s.as_fd().try_clone_to_owned()?;
    Ok(Upstream::over(s, socket))
}
