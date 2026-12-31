//! The SSH exit's tunnel in the VMM (ADR 0034, 0035): started with the network,
//! kept running (and restarted when `ssh` drops) until the machine stops, and
//! stopped however the VMM ends.

use std::net::{IpAddr, ToSocketAddrs as _};
use std::path::Path;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use anyhow::{Context, Result};
use zeroize::Zeroizing;

use anclav_domain::{ProxyNames, SshExit};
use anclav_vmm_protocol::server_link::{EXIT_LINK_SOCKET, PIPE_FLAG};

static SSH_TUNNEL: OnceLock<Mutex<Option<anclav_net::SshTunnel>>> = OnceLock::new();

fn ssh_tunnel_slot() -> &'static Mutex<Option<anclav_net::SshTunnel>> {
    SSH_TUNNEL.get_or_init(|| Mutex::new(None))
}

/// Reconnect counter for the active SSH exit tunnel, if one is running.
pub(crate) fn ssh_reconnects() -> Option<Arc<AtomicU64>> {
    SSH_TUNNEL
        .get()?
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .map(anclav_net::SshTunnel::reconnects)
}

/// Stops any active host-side SSH exit tunnel and removes its PID/work files.
pub fn stop_exit() {
    if let Some(slot) = SSH_TUNNEL.get()
        && let Some(mut tunnel) = slot.lock().unwrap_or_else(PoisonError::into_inner).take()
    {
        tunnel.stop();
    }
}

/// Drop guard that ensures any started SSH exit tunnel is torn down on early VMM exit.
#[derive(Debug)]
pub struct ExitGuard;

impl Drop for ExitGuard {
    fn drop(&mut self) {
        stop_exit();
    }
}

/// Returns a guard that stops any active SSH exit tunnel when dropped.
pub const fn exit_guard() -> ExitGuard {
    ExitGuard
}

/// The SSH exit's tunnel, kept running (and restarted when `ssh` drops) until the
/// machine stops (ADR 0035). With `link`, its `ssh` reaches the server only
/// through the machine's server link in the run folder, by this VMM's own pipe
/// ([`PIPE_FLAG`]): no program or path comes from the spec.
pub(crate) fn ssh_exit(ssh: &SshExit, run_dir: &Path, link: bool) -> Result<anclav_net::SshSocks> {
    let pid_file = run_dir.join(anclav_net::SSH_EXIT_PID_FILE);
    anclav_net::reap_orphan_ssh_tunnel(&pid_file);
    let cfg = anclav_net::SshTunnelConfig {
        jump: ssh.jump.clone(),
        host: ssh.host.clone(),
        port: ssh.port,
        user: ssh.user.clone(),
        known_hosts_line: ssh.known_hosts_line(),
        private_key: Zeroizing::new(ssh.private_key.clone()),
        passphrase: ssh.passphrase.clone().map(Zeroizing::new),
        route: if link {
            let me = std::env::current_exe().context("locate the VMM for the server link's pipe")?;
            Some(anclav_net::ProxyPipe {
                program: me,
                verb: PIPE_FLAG.into(),
                socket: run_dir.join(EXIT_LINK_SOCKET),
            })
        } else {
            None
        },
    };
    let tunnel =
        anclav_net::SshTunnel::start(run_dir, &cfg, Some(&pid_file)).context("start SSH exit tunnel")?;
    let names = match ssh.names {
        ProxyNames::Proxy => anclav_net::Names::Proxy,
        ProxyNames::Host => anclav_net::Names::Host,
    };
    // The server's own addresses, as `ssh` found them: never a guest's
    // destination. Behind a link, the link resolves its name. Behind a jump
    // host, resolve only the bastion (never the target hostname locally) and
    // also block the target if it is already an IP literal.
    let server = if link {
        Vec::new()
    } else if let Some(jump) = &ssh.jump {
        let mut addrs: Vec<IpAddr> = (jump.host.as_str(), jump.port)
            .to_socket_addrs()
            .map(|a| a.map(|a| a.ip()).collect())
            .unwrap_or_default();
        if let Ok(ip) = ssh.host.parse::<IpAddr>()
            && !addrs.contains(&ip)
        {
            addrs.push(ip);
        }
        addrs
    } else {
        (ssh.host.as_str(), ssh.port)
            .to_socket_addrs()
            .map(|a| a.map(|a| a.ip()).collect())
            .unwrap_or_default()
    };
    let exit = anclav_net::SshSocks::new(tunnel.socket().to_owned(), names).server_at(server);
    let prev = ssh_tunnel_slot()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .replace(tunnel);
    if let Some(mut old) = prev {
        old.stop();
    }
    Ok(exit)
}
