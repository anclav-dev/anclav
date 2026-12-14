//! Auto-discovery of remote SSH hosts from the user's local `~/.ssh/config`.

use anclav_domain::Server;

use crate::error::{AppError, StepExt};
use crate::ports::{PortResult, ProfileStore, RemoteHost, ServerStore, ServerVault};
use crate::servers::ServersService;

/// A remote SSH host discovered from the user's local `~/.ssh/config`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredSshHost {
    pub alias: String,
    pub host: String,
    pub port: u16,
    pub user: Option<String>,
}

/// Port for discovering candidate remote servers from local SSH configuration.
pub trait SshConfigDiscoverer {
    fn discover(&self) -> PortResult<Vec<DiscoveredSshHost>>;
}

/// Keeps only discovered hosts whose `(host, port)` is not already configured in `existing`.
#[must_use]
pub fn filter_unadded_ssh_hosts(
    discovered: Vec<DiscoveredSshHost>,
    existing: &[Server],
) -> Vec<DiscoveredSshHost> {
    discovered
        .into_iter()
        .filter(|d| {
            !existing
                .iter()
                .any(|s| s.port.get() == d.port && s.host.as_str().eq_ignore_ascii_case(&d.host))
        })
        .collect()
}

impl<P: ProfileStore, S: ServerStore, R: RemoteHost, K: ServerVault> ServersService<'_, P, S, R, K> {
    /// Discovers hosts from local SSH configuration that are not yet added as servers.
    pub fn discover_ssh_hosts(
        &self,
        discoverer: &impl SshConfigDiscoverer,
    ) -> Result<Vec<DiscoveredSshHost>, AppError> {
        let existing = self.list()?;
        let hosts = discoverer.discover().step("discover hosts in ~/.ssh/config")?;
        Ok(filter_unadded_ssh_hosts(hosts, &existing))
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;

    use anclav_domain::{KeyName, SSH_PORT, ServerHost, ServerId, ServerKey, ServerName, ServerUser};

    use super::*;

    fn server(host: &str, port: u16) -> Server {
        Server::new(
            ServerId::try_from("0123456789abcdef").unwrap(),
            ServerName::try_from("box").unwrap(),
            ServerHost::try_from(host).unwrap(),
            NonZeroU16::new(port).unwrap_or(SSH_PORT),
            ServerUser::try_from("deploy").unwrap(),
            ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
        )
    }

    #[test]
    fn filters_out_hosts_matching_existing_server_host_case_insensitively_and_port() {
        let existing = vec![server("Prod.Example.com", 22), server("203.0.113.10", 2222)];
        let discovered = vec![
            DiscoveredSshHost {
                alias: "prod".into(),
                host: "prod.example.com".into(),
                port: 22,
                user: Some("deploy".into()),
            },
            DiscoveredSshHost {
                alias: "prod-alt-port".into(),
                host: "prod.example.com".into(),
                port: 2222,
                user: Some("deploy".into()),
            },
            DiscoveredSshHost {
                alias: "hetzner".into(),
                host: "203.0.113.10".into(),
                port: 2222,
                user: None,
            },
            DiscoveredSshHost {
                alias: "staging".into(),
                host: "198.51.100.5".into(),
                port: 22,
                user: Some("ops".into()),
            },
        ];

        let kept = filter_unadded_ssh_hosts(discovered, &existing);
        let aliases: Vec<&str> = kept.iter().map(|h| h.alias.as_str()).collect();
        assert_eq!(aliases, vec!["prod-alt-port", "staging"]);
    }
}
