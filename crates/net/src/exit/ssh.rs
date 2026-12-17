//! The SSH exit (ADR 0034): connections leave from the person's own server, through
//! the `ssh -D` tunnel's SOCKS5 socket (`crate::ssh_tunnel`). The socket is a file
//! in a private directory: no other user or process of the computer can open it,
//! and no one can take its place while the tunnel restarts (ADR 0035).

use std::net::IpAddr;
use std::path::PathBuf;

use tokio::net::UnixStream;

use super::{ExitError, Names, PROXY_CONNECT_TIMEOUT, Target, Upstream, resolve, socks5};
use crate::guard::{Far, Guard, Open, opened};
use crate::why::Why;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshSocks {
    socket: PathBuf,
    names: Names,
    /// The server's own addresses, refused as destinations from the start.
    server: Vec<IpAddr>,
}

impl SshSocks {
    pub const fn new(socket: PathBuf, names: Names) -> Self {
        Self {
            socket,
            names,
            server: Vec::new(),
        }
    }

    /// The server's addresses (what `ssh` connects to), known up front (ADR 0035).
    #[must_use]
    pub fn server_at(self, server: Vec<IpAddr>) -> Self {
        Self { server, ..self }
    }

    pub(crate) fn server(&self) -> &[IpAddr] {
        &self.server
    }

    async fn reach(&self) -> Result<UnixStream, ExitError> {
        match tokio::time::timeout(PROXY_CONNECT_TIMEOUT, UnixStream::connect(&self.socket)).await {
            Ok(Ok(s)) => Ok(s),
            Ok(Err(e)) => Err(ExitError::Down {
                why: Why::ProxyUnreachable,
                detail: Some(format!("the SSH tunnel is not running: {e}")),
            }),
            Err(_) => Err(ExitError::down(Why::ProxyTimedOut)),
        }
    }

    async fn open(&self, target: Target) -> Result<Upstream, ExitError> {
        let s = self.reach().await?;
        let io = socks5::handshake(s, &target, None).await?;
        Ok(Upstream {
            io: Box::new(io),
            socket: None,
        })
    }

    /// A connection to `target` from the server. The server is the person's own:
    /// a guest's name is looked up through the tunnel and checked first, and
    /// `sshd` gets the checked address, never a name it would resolve again.
    pub(super) async fn connect(&self, target: &Target, guard: &Guard) -> Result<Upstream, ExitError> {
        let screen = guard.screen_known(Far::Ours).await;
        let open: Open<'_> = &|t| opened(self.open(t));
        let target = resolve::route(target, self.names, &screen, resolve::lookup, |name, v6| {
            guard.lookup(name, open, v6)
        })
        .await?;
        self.open(target).await
    }

    /// Whether the tunnel takes connections.
    pub(super) async fn probe(&self) -> Result<(), ExitError> {
        self.reach().await.map(drop)
    }
}
