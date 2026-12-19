//! `DirectHost` (non-KVM VPS) lifecycle for [`RemoteMachines`] (ADR 0032).
//!
//! Starts `anclav-direct@<id>.service` without uploading any guest image or creating
//! disks, keeps decrypted API keys strictly in host RAM inside [`VaultProxyHandle`],
//! forwards `control.sock` / `ssh.sock` / `sync.sock` (`-L`), and attaches a rotated
//! reverse forward (`-R`) for `vault-proxy.sock` with automatic sleep/wake recovery.

use std::net::{IpAddr, ToSocketAddrs};
use std::sync::{Arc, PoisonError};

use anclav_app::{
    BootPlan, MachineReach, ProfileStore, RuntimeStatus, SecretVault, ServerStore, ServerVault,
};
use anclav_domain::{Endpoint, EnvVar, ExitAddress, MachineCommand, Profile, SecretVar, Server, UnitState};
use anclav_vmm_client::status;
use anclav_vmm_protocol::{CONTROL_SOCKET, SSH_SOCKET, SYNC_SOCKET, VIEW_SOCKET};
use serde::Serialize;

use crate::direct_vault::{Served, next_vault_proxy_socket};
use crate::machines::{RemoteMachines, Result, private_dir};
use crate::vault_dial::ServerCall;
use crate::vault_proxy::VaultProxyHandle;

pub(crate) const DIRECT_FORWARDED: [&str; 4] = [CONTROL_SOCKET, SSH_SOCKET, VIEW_SOCKET, SYNC_SOCKET];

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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    computer_tools: Vec<String>,
}

impl<P: ProfileStore, S: ServerStore, K: ServerVault + SecretVault> RemoteMachines<P, S, K> {
    /// The vault proxy's way to the model APIs: a TCP connection opened from
    /// `server` (`ssh -W`, over its connection and route), so a `DirectHost`
    /// profile's API requests leave from the VPS like the rest of its traffic.
    pub(crate) fn dial_from(&self, server: &Server) -> ServerCall {
        let (remote, server) = (Arc::clone(&self.remote), server.clone());
        Arc::new(move |host: &str, port: u16| remote.call(&server, &["-W", &format!("{host}:{port}")]))
    }

    pub(crate) fn profile_session_secrets(&self, profile: Option<&Profile>) -> Result<Vec<SecretVar>> {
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
        self.check_part(server)?;
        let report = self.helper(server, id, &MachineCommand::Status, &[])?;
        if report.state == UnitState::Running {
            return Err(format!("{id} is already running").into());
        }

        let dir = self.dir(id);
        private_dir(&dir)?;
        // A proxy this process kept of the machine's last run serves nothing
        // now; another process's lets go at its next read. This run is new.
        self.stop_bridge(Some(server), id);
        self.stop_vault_proxy(id);
        let lease = self.new_vault_lease(id)?;
        let proxy = VaultProxyHandle::on_server(
            next_vault_proxy_socket(&dir),
            &plan.guest.secrets,
            self.dial_from(server),
        )?;
        let ssh_public_key = plan.guest.authorized_keys.first().map_or("", String::as_str);
        let computer_tools = plan
            .host_build
            .as_ref()
            .map(|hb| hb.enabled_tools.iter().map(|t| t.name.clone()).collect())
            .unwrap_or_default();
        let payload = serde_json::to_vec(&DirectStartPayload {
            profile_id: id.as_str(),
            proxy_token: proxy.token(),
            ssh_public_key,
            ssh_port: server.port.get(),
            environment: &plan.guest.environment,
            endpoints: &plan.guest.endpoints,
            pinned_ports: &plan.pinned_ports,
            computer_tools,
        })?;

        let mut started_unit = false;
        let gate = self.attach_gate(id);
        let attaching = gate.lock().unwrap_or_else(PoisonError::into_inner);
        let launched: Result<()> = (|| {
            let started = self.helper(server, id, &MachineCommand::StartDirect, &payload)?;
            started_unit = true;
            self.keep_vault_proxy(server, id, Served::new(proxy, lease));
            self.forward_direct_attaching(server, id, &started.run)?;
            let session_vars = crate::direct_vault::direct_session_vars(&plan.guest.secrets, None);
            if !session_vars.is_empty() {
                let _ = self.machine(id).set_session_secrets(&session_vars)?;
            }
            if let Some(ref hb) = plan.host_build {
                self.attach_bridge_on_start(server, id, &started.run, hb)?;
            }
            let mut starting = status::setting_up(&dir);
            if let RuntimeStatus::Running { reach, .. } = &mut starting {
                *reach = MachineReach::Connected;
            }
            self.remember(id, &starting);
            Ok(())
        })();
        drop(attaching);

        if launched.is_err() {
            self.sync.stop_all(id);
            self.stop_bridge(Some(server), id);
            self.stop_vault_proxy(id);
            if started_unit {
                let _ = self.helper(server, id, &MachineCommand::Stop, &[]);
                self.remote.unforward_dir(Some(server), &dir);
            }
        }
        launched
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
        if server.routed() {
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
        city: None,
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
