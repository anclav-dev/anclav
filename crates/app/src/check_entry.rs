//! Where a check of an exit asks from (ADR 0029): through the entry hop a profile's
//! own connections take, so checking a proxy (its reachability, its address, its IP
//! quality) never shows the proxy this computer's address while an entry hop is on.
//! A saved proxy is checked through the hop of a profile that uses it when any
//! does, whoever asks for the check.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use anclav_domain::{EntryConfig, EntryRoute, Profile, ProfileId, ProxyId, PublicExit};

use crate::entry::{
    BootEntry, default_entry_config, entry_route_from_here, resolve_entry_config_for_proxy_probe,
};
use crate::error::{AppError, StepExt};
use crate::ports::{ProfileStore, SecretVault};
use crate::stored::load;

/// Where a profile's SSH entry tunnel socket is (it may not run).
pub type SshSocketOf = Arc<dyn Fn(&ProfileId) -> PathBuf + Send + Sync>;

/// What a check goes through.
#[derive(Clone, Default)]
pub struct CheckRoute {
    /// The global default entry hop (`settings.json`).
    pub default_entry: EntryRoute,
    /// The profile the check is made for (its exit was just saved): its effective
    /// entry hop applies instead of the default.
    pub profile: Option<ProfileId>,
    /// Where profiles' SSH entry tunnel sockets are.
    pub ssh_socket: Option<SshSocketOf>,
}

impl fmt::Debug for CheckRoute {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CheckRoute")
            .field("default_entry", &self.default_entry)
            .field("profile", &self.profile)
            .finish_non_exhaustive()
    }
}

impl CheckRoute {
    /// A check made for no profile: through the global default entry hop.
    pub fn by_default(default_entry: EntryRoute) -> Self {
        Self {
            default_entry,
            ..Self::default()
        }
    }

    /// The route for checking saved proxy `proxy`: this route's profile when its
    /// entry hop is on, else the first profile using the proxy whose hop is on;
    /// otherwise this route as it is.
    pub fn for_saved(&self, proxy: &ProxyId, profiles: &impl ProfileStore) -> Result<Self, AppError> {
        let mut all = profiles.list().step("list profiles")?;
        all.sort_by(|a, b| a.id.as_str().cmp(b.id.as_str()));
        let hidden = |p: &&Profile| !entry_route_from_here(p, &self.default_entry).is_off();
        let asked = self
            .profile
            .as_ref()
            .and_then(|id| all.iter().find(|p| &p.id == id))
            .filter(hidden);
        let user = || {
            all.iter()
                .filter(|p| matches!(&p.exit, PublicExit::Saved { id } if id == proxy))
                .find(hidden)
        };
        Ok(match asked.or_else(user) {
            Some(p) => Self {
                profile: Some(p.id.clone()),
                ..self.clone()
            },
            None => self.clone(),
        })
    }
}

fn boot_entry_from_config(
    config: EntryConfig,
    isolation: Option<String>,
    socket: Option<PathBuf>,
) -> Result<BootEntry, AppError> {
    Ok(match config {
        EntryConfig::Off => BootEntry::Direct,
        EntryConfig::Http(p) => BootEntry::Http(p),
        EntryConfig::Socks5(p) => BootEntry::Socks5(p),
        EntryConfig::Tor { port } => BootEntry::Tor { port, isolation },
        EntryConfig::WireGuard(w) => BootEntry::WireGuard(w),
        EntryConfig::SshServer(_) => match socket.filter(|s| s.exists()) {
            Some(socket) => BootEntry::ssh_socket(socket),
            None => {
                return Err(AppError::at(
                    "resolve SSH entry hop",
                    "the SSH entry tunnel is not running; start the profile first".into(),
                ));
            }
        },
    })
}

/// The entry hop `route` resolves to for checks and probes from this computer,
/// fail-closed: always honours the effective entry hop from this computer (never
/// short-circuiting on offline profiles or remote profiles on `Inherit`, and never
/// rejecting against the profile's old saved `Tor`/`WireGuard`/`Ssh` exit). An SSH
/// server entry without its running tunnel is an error, never a check straight from
/// this computer.
pub fn check_entry(
    route: &CheckRoute,
    profiles: &impl ProfileStore,
    vault: &impl SecretVault,
) -> Result<BootEntry, AppError> {
    let (config, isolation) = match &route.profile {
        Some(id) => {
            let profile = load(profiles, id)?;
            let config = resolve_entry_config_for_proxy_probe(&profile, &route.default_entry, vault)?;
            (config, Some(profile.id.as_str().to_owned()))
        }
        None => (default_entry_config(&route.default_entry, vault)?, None),
    };
    let socket = match (&route.profile, &route.ssh_socket) {
        (Some(id), Some(of)) => Some(of(id)),
        _ => None,
    };
    boot_entry_from_config(config, isolation, socket)
}

#[cfg(test)]
mod tests {
    use anclav_domain::{Exit, Proxy, ServerId};
    use rand::SeedableRng;

    use super::*;
    use crate::entry::{ProfileEntryChoice, save_default_entry, set_profile_entry};
    use crate::fakes::{FakeHost, FakeStore, FakeVault};
    use crate::profiles::ProfileService;

    #[test]
    fn a_check_goes_through_the_default_hop_or_the_profiles_own() {
        let store = FakeStore::default();
        let vault = FakeVault::default();
        let hop = Proxy::new("hop.example", 1080, None).unwrap();
        let default = save_default_entry(&EntryConfig::Socks5(hop.clone()), &vault).unwrap();
        let route = CheckRoute::by_default(default.clone());
        assert_eq!(
            check_entry(&route, &store, &vault).unwrap(),
            BootEntry::Socks5(hop)
        );

        let profiles = ProfileService::new(&store, &FakeHost, &vault);
        let p = profiles
            .create("Work", &mut rand::rngs::StdRng::seed_from_u64(7))
            .unwrap();
        profiles
            .set_exit(&p.id, &"socks5://exit.example:1080".parse::<Exit>().unwrap())
            .unwrap();
        let own = Proxy::new("own-hop.example", 8080, None).unwrap();
        set_profile_entry(
            &store,
            &vault,
            &crate::NoProxies,
            &p.id,
            ProfileEntryChoice::Custom(EntryConfig::Http(own.clone())),
        )
        .unwrap();
        let for_profile = CheckRoute {
            profile: Some(p.id.clone()),
            ..route
        };
        assert_eq!(
            check_entry(&for_profile, &store, &vault).unwrap(),
            BootEntry::Http(own)
        );
    }

    #[test]
    fn an_ssh_entry_without_its_tunnel_fails_closed() {
        let store = FakeStore::default();
        let vault = FakeVault::default();
        let ssh = EntryRoute::SshServer {
            server_id: ServerId::try_from("0123456789abcdef").unwrap(),
        };
        let route = CheckRoute::by_default(ssh);
        assert!(check_entry(&route, &store, &vault).is_err());
        let gone = CheckRoute {
            ssh_socket: Some(Arc::new(|_: &ProfileId| {
                PathBuf::from("/nonexistent/entry-ssh.sock")
            })),
            ..route
        };
        assert!(check_entry(&gone, &store, &vault).is_err());
    }

    #[test]
    fn check_entry_and_for_saved_never_bypass_entry_for_offline_or_remote_profiles() {
        use anclav_domain::Location;

        let store = FakeStore::default();
        let vault = FakeVault::default();
        let global_hop = Proxy::new("global-hop.example", 1080, None).unwrap();
        let default = save_default_entry(&EntryConfig::Socks5(global_hop.clone()), &vault).unwrap();
        let saved_proxy = ProxyId::try_from("0123456789ab").unwrap();

        let profiles = ProfileService::new(&store, &FakeHost, &vault);
        let offline = profiles
            .create("Offline", &mut rand::rngs::StdRng::seed_from_u64(11))
            .unwrap();
        // Default profile exit is PublicExit::None (offline): must still use global hop.
        let offline_route = CheckRoute {
            profile: Some(offline.id.clone()),
            ..CheckRoute::by_default(default.clone())
        };
        let resolved = offline_route.for_saved(&saved_proxy, &store).unwrap();
        assert_eq!(resolved.profile.as_ref(), Some(&offline.id));
        assert_eq!(
            check_entry(&resolved, &store, &vault).unwrap(),
            BootEntry::Socks5(global_hop.clone())
        );

        // Custom entry on offline profile must also be honoured (never Direct).
        let custom_hop = Proxy::new("custom-hop.example", 8080, None).unwrap();
        set_profile_entry(
            &store,
            &vault,
            &crate::NoProxies,
            &offline.id,
            ProfileEntryChoice::Custom(EntryConfig::Http(custom_hop.clone())),
        )
        .unwrap();
        let resolved = offline_route.for_saved(&saved_proxy, &store).unwrap();
        assert_eq!(resolved.profile.as_ref(), Some(&offline.id));
        assert_eq!(
            check_entry(&resolved, &store, &vault).unwrap(),
            BootEntry::Http(custom_hop)
        );

        // Remote profile on Inherit must still honour the global entry hop from this computer,
        // both when asked directly and when discovered via `for_saved` as a user of the proxy.
        let mut remote = profiles
            .create("Remote", &mut rand::rngs::StdRng::seed_from_u64(12))
            .unwrap();
        remote.location = Location::Server(ServerId::try_from("0123456789abcdef").unwrap());
        remote.exit = PublicExit::Saved {
            id: saved_proxy.clone(),
        };
        store.save(&remote).unwrap();

        let remote_route = CheckRoute {
            profile: Some(remote.id.clone()),
            ..CheckRoute::by_default(default.clone())
        };
        let resolved = remote_route.for_saved(&saved_proxy, &store).unwrap();
        assert_eq!(resolved.profile.as_ref(), Some(&remote.id));
        assert_eq!(
            check_entry(&resolved, &store, &vault).unwrap(),
            BootEntry::Socks5(global_hop.clone())
        );

        // Even when another profile with EntryOverride::Off asks to check `saved_proxy`,
        // `for_saved` picks the remote profile on Inherit (whose hop from here is on) -> never Direct.
        let unhidden = profiles
            .create("Unhidden", &mut rand::rngs::StdRng::seed_from_u64(13))
            .unwrap();
        set_profile_entry(
            &store,
            &vault,
            &crate::NoProxies,
            &unhidden.id,
            ProfileEntryChoice::Off,
        )
        .unwrap();
        let asked_unhidden = CheckRoute {
            profile: Some(unhidden.id),
            ..CheckRoute::by_default(default)
        };
        let resolved = asked_unhidden.for_saved(&saved_proxy, &store).unwrap();
        assert_eq!(resolved.profile.as_ref(), Some(&remote.id));
        assert_eq!(
            check_entry(&resolved, &store, &vault).unwrap(),
            BootEntry::Socks5(global_hop)
        );
    }

    #[test]
    fn check_entry_and_for_saved_allow_checking_saved_proxy_from_tor_wireguard_or_ssh_profile() {
        use anclav_domain::{ProxyNames, SshExit, TorConfig, WireGuard};

        let store = FakeStore::default();
        let vault = FakeVault::default();
        let global_hop = Proxy::new("global-hop.example", 1080, None).unwrap();
        let default = save_default_entry(&EntryConfig::Socks5(global_hop.clone()), &vault).unwrap();
        let saved_proxy = ProxyId::try_from("fedcba987654").unwrap();
        let profiles = ProfileService::new(&store, &FakeHost, &vault);

        let wg_conf = "\
[Interface]
PrivateKey = AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=
Address = 10.66.0.2/32
[Peer]
PublicKey = AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI=
Endpoint = 198.51.100.1:51820
AllowedIPs = 0.0.0.0/0
";
        let ssh = SshExit::new(
            "vps.example",
            22,
            "deploy",
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl",
            ProxyNames::Proxy,
            "-----BEGIN OPENSSH PRIVATE KEY-----\nfake\n-----END OPENSSH PRIVATE KEY-----\n".into(),
            None,
        )
        .unwrap();

        for (seed, exit) in [
            (21u64, Exit::Tor(TorConfig::default())),
            (
                22u64,
                Exit::WireGuard(Box::new(WireGuard::from_conf(wg_conf).unwrap())),
            ),
            (23u64, Exit::Ssh(Box::new(ssh))),
        ] {
            let p = profiles
                .create(&format!("P{seed}"), &mut rand::rngs::StdRng::seed_from_u64(seed))
                .unwrap();
            profiles.set_exit(&p.id, &exit).unwrap();
            let route = CheckRoute {
                profile: Some(p.id.clone()),
                ..CheckRoute::by_default(default.clone())
            };
            let resolved = route.for_saved(&saved_proxy, &store).unwrap();
            assert_eq!(resolved.profile.as_ref(), Some(&p.id));
            assert_eq!(
                check_entry(&resolved, &store, &vault).unwrap(),
                BootEntry::Socks5(global_hop.clone()),
                "must resolve entry hop even when old exit is incompatible (seed={seed})"
            );
        }
    }
}
