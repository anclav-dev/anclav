//! `DirectHost` (non-KVM VPS) lifecycle for [`RemoteMachines`] (ADR 0032).
//!
//! Starts `anclav-direct@<id>.service` without uploading any guest image or creating
//! disks, keeps decrypted API keys strictly in host RAM inside [`VaultProxyHandle`],
//! forwards `control.sock` / `ssh.sock` / `sync.sock` (`-L`), and attaches a rotated
//! reverse forward (`-R`) for `vault-proxy.sock` with automatic sleep/wake recovery.

use std::net::{IpAddr, ToSocketAddrs};
use std::path::PathBuf;
use std::sync::PoisonError;
use std::sync::atomic::{AtomicU64, Ordering};

use anclav_app::{
    BootPlan, MachineReach, ProfileStore, RemoteHost, RuntimeStatus, SecretVault, ServerStore, ServerVault,
};
use anclav_domain::{
    Endpoint, EnvVar, Exit, ExitAddress, MachineCommand, Profile, ProfileId, PublicExit, RemoteFolder,
    SecretValue, SecretVar, Server, UnitState,
};
use anclav_vmm_client::status;
use anclav_vmm_protocol::{CONTROL_SOCKET, SSH_SOCKET, SYNC_SOCKET, VIEW_SOCKET};
use serde::Serialize;

use crate::machines::{RemoteMachines, Result, private_dir};
use crate::vault_proxy::VaultProxyHandle;

pub(crate) const DIRECT_FORWARDED: [&str; 4] = [CONTROL_SOCKET, SSH_SOCKET, VIEW_SOCKET, SYNC_SOCKET];
const DIRECT_PROXY_TOKEN_VAR: &str = "ANCLAV_DIRECT_PROXY_TOKEN";
static VAULT_PROXY_SEQ: AtomicU64 = AtomicU64::new(0);

fn next_vault_proxy_socket(dir: &std::path::Path) -> PathBuf {
    let seq = VAULT_PROXY_SEQ.fetch_add(1, Ordering::Relaxed);
    dir.join(format!("vp-{}-{seq}.sock", std::process::id()))
}

/// Non-secret JSON handed over stdin to `anclav-remote start-direct` (mirrors `DirectConfig`).
#[derive(Serialize)]
struct DirectStartPayload<'a> {
    profile_id: &'a str,
    proxy_token: &'a str,
    ssh_public_key: &'a str,
    ssh_port: u16,
    environment: &'a [EnvVar],
    endpoints: &'a [Endpoint],
    pinned_ports: &'a [u16],
}

impl<P: ProfileStore, S: ServerStore, K: ServerVault + SecretVault> RemoteMachines<P, S, K> {
    fn resolved_route(&self, server: &Server) -> Result<Option<Exit>> {
        if matches!(server.route, PublicExit::System) {
            return Ok(None);
        }
        let server_secrets = ServerVault::get(&self.vault, &server.id)?;
        let route = server.route.clone().join(server_secrets.route)?;
        Ok(Some(route))
    }

    fn profile_session_secrets(&self, profile: Option<&Profile>) -> Result<Vec<SecretVar>> {
        let Some(p) = profile else {
            return Ok(Vec::new());
        };
        if !p.agents_enabled {
            return Ok(Vec::new());
        }
        let Some(vid) = p.vault_id.as_ref() else {
            return Ok(Vec::new());
        };
        Ok(SecretVault::get(&self.vault, vid)?.sessions())
    }

    pub(crate) fn start_direct(&self, profile: &Profile, server: &Server, plan: &BootPlan) -> Result<()> {
        let id = &profile.id;
        Self::check_start_allowed(id, profile, server)?;
        let report = self.helper(server, id, &MachineCommand::Status, &[])?;
        if report.state == UnitState::Running {
            return Err(format!("{id} is already running").into());
        }

        let dir = self.dir(id);
        private_dir(&dir)?;
        let route = self.resolved_route(server)?;
        let proxy = VaultProxyHandle::start_routed(
            next_vault_proxy_socket(&dir),
            &plan.guest.secrets,
            route.as_ref(),
        )?;
        let ssh_public_key = plan.guest.authorized_keys.first().map_or("", String::as_str);
        let payload = serde_json::to_vec(&DirectStartPayload {
            profile_id: id.as_str(),
            proxy_token: proxy.token(),
            ssh_public_key,
            ssh_port: server.port.get(),
            environment: &plan.guest.environment,
            endpoints: &plan.guest.endpoints,
            pinned_ports: &plan.pinned_ports,
        })?;

        let mut started_unit = false;
        let launched: Result<()> = (|| {
            let started = self.helper(server, id, &MachineCommand::StartDirect, &payload)?;
            started_unit = true;
            {
                let mut proxies = self.vault_proxies.lock().unwrap_or_else(PoisonError::into_inner);
                proxies.insert(id.clone(), proxy);
            }
            self.forward_direct(server, id, &started.run)?;
            let mut starting = status::setting_up(&dir);
            if let RuntimeStatus::Running { reach, .. } = &mut starting {
                *reach = MachineReach::Connected;
            }
            self.remember(id, &starting);
            Ok(())
        })();

        if launched.is_err() {
            self.sync.stop_all(id);
            self.stop_vault_proxy(id);
            if started_unit {
                let _ = self.helper(server, id, &MachineCommand::Stop, &[]);
                self.remote.unforward_dir(Some(server), &dir);
            }
        }
        launched
    }

    pub(crate) fn forward_direct(&self, server: &Server, id: &ProfileId, run: &RemoteFolder) -> Result<()> {
        let dir = self.dir(id);
        private_dir(&dir)?;
        for socket in DIRECT_FORWARDED {
            self.remote
                .forward(server, &dir.join(socket), &format!("{}/{socket}", run.as_str()))?;
        }
        let existing_sock = self
            .vault_proxies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            .map(|h| h.socket_path().to_path_buf());
        if let Some(local_sock) = existing_sock {
            self.remote.forward_reverse(server, &local_sock, run.as_str())?;
            return Ok(());
        }
        // Desktop restart re-attach: spin up a fresh host VaultProxyHandle with current
        // vault keys + server route, attach its reverse socket, and rotate the dummy token
        // on the already-running daemon without restarting it.
        let profile = self.profiles.load(id)?;
        let secrets = self.profile_session_secrets(profile.as_ref())?;
        let route = self.resolved_route(server)?;
        let proxy = VaultProxyHandle::start_routed(next_vault_proxy_socket(&dir), &secrets, route.as_ref())?;
        let local_sock = proxy.socket_path().to_path_buf();
        let rotated_token = proxy.token().to_owned();
        self.remote.forward_reverse(server, &local_sock, run.as_str())?;
        let value = SecretValue::try_from(rotated_token)?;
        let var = SecretVar {
            name: DIRECT_PROXY_TOKEN_VAR.to_owned(),
            value,
        };
        self.machine(id).set_session_secrets(&[var])?;
        let mut proxies = self.vault_proxies.lock().unwrap_or_else(PoisonError::into_inner);
        proxies.insert(id.clone(), proxy);
        Ok(())
    }

    pub(crate) fn stop_vault_proxy(&self, id: &ProfileId) {
        let handle = self
            .vault_proxies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id);
        if let Some(h) = handle {
            h.stop();
        }
    }

    /// Hot-updates in-RAM API keys on the host `vault_proxy` when `id` is a running
    /// `DirectHost` profile. Returns `None` for `MicroVm` profiles.
    pub(crate) fn update_direct_secrets(&self, id: &ProfileId, secrets: &[SecretVar]) -> Option<bool> {
        let proxies = self.vault_proxies.lock().unwrap_or_else(PoisonError::into_inner);
        let handle = proxies.get(id)?;
        handle.update_secrets(secrets);
        Some(true)
    }

    pub(crate) fn direct_port_open(&self, server: &Server, id: &ProfileId, guest_port: u16) -> Result<u16> {
        if let Some(&existing) = self
            .tcp_ports
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&(id.clone(), guest_port))
        {
            return Ok(existing);
        }
        let host_port = std::net::TcpListener::bind(("127.0.0.1", guest_port))
            .or_else(|_| std::net::TcpListener::bind("127.0.0.1:0"))?
            .local_addr()?
            .port();
        self.remote
            .reach(server, || ServerVault::get(&self.vault, &server.id))?;
        self.remote
            .forward_tcp(server, &self.dir(id), host_port, guest_port)?;
        self.tcp_ports
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert((id.clone(), guest_port), host_port);
        Ok(host_port)
    }

    pub(crate) fn direct_port_close(&self, server: &Server, id: &ProfileId, guest_port: u16) {
        let host_port = self
            .tcp_ports
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&(id.clone(), guest_port));
        let _ = self
            .remote
            .reach(server, || ServerVault::get(&self.vault, &server.id));
        self.remote
            .unforward_tcp(server, &self.dir(id), guest_port, host_port);
    }

    pub(crate) fn close_all_direct_ports(&self, server: Option<&Server>, id: &ProfileId) {
        let pairs: Vec<(u16, u16)> = {
            let mut map = self.tcp_ports.lock().unwrap_or_else(PoisonError::into_inner);
            let keys: Vec<(ProfileId, u16)> = map.keys().filter(|(pid, _)| pid == id).cloned().collect();
            keys.into_iter()
                .filter_map(|k| map.remove(&k).map(|local| (k.1, local)))
                .collect()
        };
        if let Some(server) = server {
            let dir = self.dir(id);
            for (guest_port, local_port) in pairs {
                self.remote
                    .unforward_tcp(server, &dir, guest_port, Some(local_port));
            }
        }
    }

    /// Merges active host loopback `tcp_ports` into `RuntimeStatus::Running::ports`.
    pub(crate) fn with_direct_ports(&self, id: &ProfileId, mut status: RuntimeStatus) -> RuntimeStatus {
        let RuntimeStatus::Running { ports, .. } = &mut status else {
            return status;
        };
        let active: Vec<(u16, u16)> = self
            .tcp_ports
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter_map(|((pid, gp), &hp)| (pid == id).then_some((*gp, hp)))
            .collect();
        for (gp, hp) in active {
            if let Some(row) = ports.iter_mut().find(|p| p.guest_port == gp) {
                row.host_port = Some(hp);
            }
        }
        status
    }
}

/// Resolves the VPS's IP address for `DirectHost` status & Network display.
///
/// Security invariant: NEVER invoke host DNS (`to_socket_addrs`) when the
/// server is reached through a proxy or WireGuard route — doing so would
/// leak the VPS hostname to the host's local resolver. IP literals parse
/// offline for every route.
pub(crate) fn direct_exit_address(server: &Server) -> Option<ExitAddress> {
    let host = server.host.as_str();
    let ip = host.parse::<IpAddr>().ok().or_else(|| {
        if !matches!(server.route, PublicExit::System) {
            return None;
        }
        (host, server.port.get())
            .to_socket_addrs()
            .ok()?
            .next()
            .map(|a| a.ip())
    })?;
    Some(ExitAddress::Found {
        ip,
        country: None,
        timezone: None,
        coords: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use anclav_domain::{
        KeyName, ProxyNames, PublicExit, PublicProxy, SSH_PORT, ServerHost, ServerId, ServerKey, ServerName,
        ServerUser,
    };

    fn sample_server(host: &str, route: PublicExit) -> Server {
        let mut s = Server::new(
            ServerId::try_from("0123456789abcdef").unwrap(),
            ServerName::try_from("vps").unwrap(),
            ServerHost::try_from(host).unwrap(),
            SSH_PORT,
            ServerUser::try_from("anclav").unwrap(),
            ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
        );
        s.route = route;
        s
    }

    #[test]
    fn direct_exit_address_never_resolves_hostname_over_host_dns_for_routed_server() {
        let socks = PublicExit::Socks5(PublicProxy {
            host: "127.0.0.1".to_owned(),
            port: 1080,
            user: None,
            names: ProxyNames::default(),
        });
        // Even `localhost` must NOT be resolved via host DNS when a proxy route is configured.
        let routed_domain = sample_server("localhost", socks.clone());
        assert!(direct_exit_address(&routed_domain).is_none());

        // IP literals still parse offline regardless of route.
        let routed_ip = sample_server("203.0.113.42", socks);
        assert!(matches!(
            direct_exit_address(&routed_ip),
            Some(ExitAddress::Found { ip, .. }) if ip.to_string() == "203.0.113.42"
        ));

        // Direct route permits host resolution.
        let direct_ip = sample_server("198.51.100.7", PublicExit::System);
        assert!(matches!(
            direct_exit_address(&direct_ip),
            Some(ExitAddress::Found { ip, .. }) if ip.to_string() == "198.51.100.7"
        ));
    }
}
