//! Userspace WireGuard entry hop: reuses `crate::wg::tunnel::Tunnel` + smoltcp
//! `Medium::Ip` to open TCP streams to an exit proxy *inside* the WireGuard tunnel.
//!
//! Strict fail-closed:
//! - Exit proxy domain names are resolved exclusively via UDP/53 *inside* the
//!   WireGuard tunnel (`dns_wire`), never via the host's DNS resolver.
//! - If the WireGuard tunnel is down or fails to hand-shake, every connect and
//!   probe immediately fails with `ExitError::EntryDown { why: EntryTunnelDown }`.

use std::net::Ipv6Addr;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use tokio::sync::{mpsc, oneshot};

use crate::exit::{ExitError, Host, Target, Upstream};
use crate::wg::WgConfig;
use crate::wg::tunnel::State as TunnelState;
use crate::why::Why;

#[path = "wg_driver.rs"]
mod driver;

/// Outer guard on `WgClient::ask`: strictly longer than DNS (8 s) + TCP connect (10 s)
/// and `PROXY_CONNECT_TIMEOUT` (15 s) so per-phase timeouts always attribute the hop first.
const ASK_TIMEOUT: Duration = Duration::from_secs(20);
/// WireGuard timer tick while streams, lookups, probes or handshakes are in flight.
const ACTIVE_TICK: Duration = Duration::from_millis(250);
/// WireGuard timer tick when the tunnel is up or idle with no active traffic.
const IDLE_TICK: Duration = Duration::from_secs(1);

enum Cmd {
    Connect {
        target: Target,
        /// A guest's destination (the system exit behind this hop): its address,
        /// the tunnel's own answer included, is checked like the WireGuard exit's.
        guest: bool,
        reply: oneshot::Sender<Result<Upstream, ExitError>>,
    },
    Probe {
        reply: oneshot::Sender<Result<(), ExitError>>,
    },
}

fn is_ipv6_literal(host: &str) -> bool {
    let bare = host
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(host);
    bare.parse::<Ipv6Addr>().is_ok()
}

/// Shared handle to a userspace WireGuard client driver task (in-tunnel DNS,
/// `AllowedIPs` enforced, IPv4-only, driver exits on drop when idle).
#[derive(Debug)]
pub struct WgClient {
    cfg: WgConfig,
    tx: Mutex<Option<mpsc::UnboundedSender<Cmd>>>,
}

impl WgClient {
    pub fn new(config: WgConfig) -> Result<Self, ExitError> {
        Ok(Self::from_config(config))
    }

    pub(crate) fn from_config(cfg: WgConfig) -> Self {
        Self {
            cfg,
            tx: Mutex::new(None),
        }
    }

    fn channel(&self) -> mpsc::UnboundedSender<Cmd> {
        let mut guard = self.tx.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(tx) = guard.as_ref()
            && !tx.is_closed()
        {
            return tx.clone();
        }
        let (tx, rx) = mpsc::unbounded_channel();
        let cfg = self.cfg.clone();
        tokio::spawn(async move { Box::pin(driver::Driver::new(cfg).run(rx)).await });
        *guard = Some(tx.clone());
        tx
    }

    async fn ask<T>(&self, cmd: Cmd, rx: oneshot::Receiver<Result<T, ExitError>>) -> Result<T, ExitError> {
        if self.channel().send(cmd).is_err() {
            return Err(ExitError::entry_down(Why::EntryTunnelDown));
        }
        match tokio::time::timeout(ASK_TIMEOUT, rx).await {
            Ok(Ok(res)) => res,
            Ok(Err(_)) => Err(ExitError::entry_down(Why::EntryTunnelDown)),
            Err(_) => Err(ExitError::entry_down(Why::EntryTimedOut)),
        }
    }

    pub async fn connect_tcp(&self, target: &Target) -> Result<Upstream, ExitError> {
        self.connect(target, false).await
    }

    /// A guest's destination, for the system exit behind this hop: an address that
    /// `policy::check_v4` refuses is never connected to, whether the guest named it
    /// or the tunnel's resolver answered it.
    pub(crate) async fn connect_guest(&self, target: &Target) -> Result<Upstream, ExitError> {
        self.connect(target, true).await
    }

    async fn connect(&self, target: &Target, guest: bool) -> Result<Upstream, ExitError> {
        if let Host::Name(name) = &target.host
            && is_ipv6_literal(name)
        {
            return Err(ExitError::Refused(Why::NoAddress));
        }
        let (reply, rx) = oneshot::channel();
        let cmd = Cmd::Connect {
            target: target.clone(),
            guest,
            reply,
        };
        self.ask(cmd, rx).await
    }

    pub async fn probe(&self) -> Result<(), ExitError> {
        let (reply, rx) = oneshot::channel();
        self.ask(Cmd::Probe { reply }, rx).await
    }
}

fn tick_interval(state: &TunnelState, has_work: bool) -> Duration {
    if !has_work && matches!(state, TunnelState::Up | TunnelState::Idle) {
        IDLE_TICK
    } else {
        ACTIVE_TICK
    }
}

#[cfg(test)]
#[path = "wg_tests.rs"]
mod tests;
