//! Whether the profile's exit lets its agents through (ADR 0022): the hosts its
//! installed harnesses and its endpoints need, each asked of the exit the
//! profile has saved, with its secrets from the vault, in memory only.

use std::path::Path;

use anclav_domain::{
    EntryConfig, EntryRoute, ExitReach, HostOutcome, HostReach, ProfileId, PublicExit, Reached, needed_hosts,
};

use crate::entry::{BootEntry, resolve_entry_config};
use crate::error::{AdapterError, AppError, StepExt};
use crate::ports::{ExitReachability, ProfileStore, ProxyStore, ProxyVault, SecretVault};
use crate::stored::{load, resolve_exit};

const STEP: &str = "ask the exit for the agents' hosts";
const SSH_ENTRY_DOWN_CODE: &str = "entrySshDown";
const SSH_ENTRY_NOT_RUNNING: &str = "the entry SSH tunnel is not running";

#[derive(Debug)]
pub struct ReachService<'a, S, V, X, P, B> {
    pub servers: &'a B,
    pub store: &'a S,
    pub vault: &'a V,
    pub exits: &'a X,
    pub proxies: &'a P,
}

impl<S: ProfileStore, V: SecretVault + ProxyVault, X: ExitReachability, P: ProxyStore, B: crate::ServerStore>
    ReachService<'_, S, V, X, P, B>
{
    /// Asks the saved exit for every needed host using no global entry hop.
    pub fn check(&self, id: &ProfileId) -> Result<ExitReach, AppError> {
        self.check_with_entry(id, &EntryRoute::Off, None)
    }

    /// Asks the saved exit for every needed host through the profile's effective
    /// fail-closed entry hop (`default_entry` + `profile.entry` + vault secrets).
    /// For `EntryRoute::SshServer`, routes through `ssh_socket` when provided and
    /// fails closed with `entrySshDown` when absent — never falls back to direct.
    pub fn check_with_entry(
        &self,
        id: &ProfileId,
        default_entry: &EntryRoute,
        ssh_socket: Option<&Path>,
    ) -> Result<ExitReach, AppError> {
        let profile = load(self.store, id)?;
        if !profile.location.is_local() {
            return Ok(ExitReach::Elsewhere);
        }
        match profile.exit {
            PublicExit::None => return Ok(ExitReach::NoExit),
            PublicExit::WireGuard(_) => return Ok(ExitReach::Tunnel),
            // An SSH exit to a kept server goes through that server's route: it
            // is checked through the running machine, never dialed from here.
            PublicExit::Ssh(_)
                if crate::ssh_exit_link::requires_server_route(&profile.exit, self.servers)? =>
            {
                return Ok(ExitReach::Tunnel);
            }
            PublicExit::Tor(_) => return Ok(ExitReach::Tor),
            PublicExit::System
            | PublicExit::Http(_)
            | PublicExit::Socks5(_)
            | PublicExit::Saved { .. }
            | PublicExit::Ssh(_) => {}
        }
        let needed = needed_hosts(&profile);
        if needed.is_empty() {
            return Ok(ExitReach::Checked(Vec::new()));
        }
        let entry = match resolve_entry_config(&profile, default_entry, self.vault, self.proxies)? {
            EntryConfig::Off => BootEntry::Direct,
            EntryConfig::Http(p) => BootEntry::Http(p),
            EntryConfig::Socks5(p) => BootEntry::Socks5(p),
            EntryConfig::Tor { port } => BootEntry::Tor {
                port,
                isolation: Some(profile.id.as_str().to_owned()),
            },
            EntryConfig::WireGuard(w) => BootEntry::WireGuard(w),
            EntryConfig::SshServer(_) => match ssh_socket {
                Some(sock) => BootEntry::ssh_socket(sock.to_owned()),
                None => {
                    return Ok(ExitReach::Checked(
                        needed
                            .into_iter()
                            .map(|needed| HostReach {
                                needed,
                                reached: Reached {
                                    outcome: HostOutcome::ExitDown,
                                    why: Some(SSH_ENTRY_DOWN_CODE.to_owned()),
                                    detail: Some(SSH_ENTRY_NOT_RUNNING.to_owned()),
                                },
                            })
                            .collect(),
                    ));
                }
            },
        };
        let exit = resolve_exit(&profile, self.vault, self.proxies)?;
        let hosts: Vec<(String, u16)> = needed.iter().map(|n| (n.host.clone(), n.port)).collect();
        let reached = self.exits.reach(&entry, &exit, &hosts).step(STEP)?;
        if reached.len() != needed.len() {
            let short: AdapterError =
                format!("answers for {} of {} hosts", reached.len(), needed.len()).into();
            return Err(short).step(STEP);
        }
        Ok(ExitReach::Checked(
            needed
                .into_iter()
                .zip(reached)
                .map(|(needed, reached)| HostReach { needed, reached })
                .collect(),
        ))
    }
}

#[cfg(test)]
#[path = "reach_tests.rs"]
mod tests;
