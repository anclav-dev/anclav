//! SSH exits kept from before an exit named its server (ADR 0034): an exit to
//! the address and port of a kept server names that server, so the server's
//! own route is used to reach it from now on (and its check goes through the
//! running machine, never a dial from this computer).

use anclav_domain::{PublicExit, Server, ServerId};

use crate::error::{AppError, StepExt};
use crate::ports::{ProfileStore, RemoteHost, ServerStore, ServerVault};
use crate::servers::ServersService;
use crate::stored::update;

/// The name of the one-time change [`ServersService::link_ssh_exits`] is, for
/// the data directory's record of changes run.
pub const SSH_EXIT_SERVERS_CHANGE: &str = "ssh-exit-servers-1";

impl<P: ProfileStore, S: ServerStore, R: RemoteHost, K: ServerVault> ServersService<'_, P, S, R, K> {
    /// Names its kept server in every SSH exit that goes to one without
    /// naming it ([`kept_for`]); returns how many profiles changed. Run once
    /// by the app's data (a start finds an unnamed one by itself too).
    pub fn link_ssh_exits(&self) -> Result<usize, AppError> {
        let servers = self.list()?;
        let pinned = |id: &ServerId| self.remote.host_key(id).ok().flatten().map(|k| k.fingerprint);
        let mut linked = 0;
        for profile in self.profiles.list().step("read the profiles")? {
            let PublicExit::Ssh(ssh) = &profile.exit else {
                continue;
            };
            if ssh.server.is_some() || ssh.jump.is_some() {
                continue;
            }
            let fingerprint = ssh.fingerprint();
            let Some(server) = kept_for(&servers, &ssh.host, ssh.port, Some(&fingerprint), pinned) else {
                continue;
            };
            let id = server.id.clone();
            update(self.profiles, &profile.id, |p| {
                if let PublicExit::Ssh(ssh) = &mut p.exit
                    && ssh.server.is_none()
                    && ssh.jump.is_none()
                {
                    ssh.server = Some(id.clone());
                }
                Ok(())
            })?;
            linked += 1;
        }
        Ok(linked)
    }
}

/// Canonicalizes a host for comparison: IPv6 literals are compressed to RFC 5952
/// form, IPv4-mapped IPv6 (`::ffff:a.b.c.d`) collapses to canonical IPv4, and
/// DNS names are lowercased. Handles legacy saved non-canonical entries.
fn canonical_host(host: &str) -> String {
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V6(v6)) => v6
            .to_ipv4_mapped()
            .map_or(std::net::IpAddr::V6(v6), std::net::IpAddr::V4)
            .to_string(),
        Ok(std::net::IpAddr::V4(v4)) => v4.to_string(),
        Err(_) => host.to_ascii_lowercase(),
    }
}

/// The kept servers at `host`:`port`.
fn kept_at<'a>(servers: &'a [Server], host: &str, port: u16) -> impl Iterator<Item = &'a Server> {
    let host = canonical_host(host);
    servers
        .iter()
        .filter(move |s| canonical_host(s.host.as_str()) == host && s.port.get() == port)
}

/// The kept server an SSH exit to `host`:`port` goes to: one whose pinned
/// host key (`pinned`) is the exit's `fingerprint` first; then one reached
/// through a route before one reached directly, so the same address kept
/// twice never makes the exit go direct.
pub fn kept_for<'a>(
    servers: &'a [Server],
    host: &str,
    port: u16,
    fingerprint: Option<&str>,
    pinned: impl Fn(&ServerId) -> Option<String>,
) -> Option<&'a Server> {
    kept_at(servers, host, port).max_by_key(|s| {
        let same_key = fingerprint.is_some_and(|f| pinned(&s.id).as_deref() == Some(f));
        (same_key, s.routed())
    })
}

/// A kept server at `host`:`port` reached through a route, if any: such an
/// address is never dialed from this computer (the server's own check is).
pub fn routed_at<'a>(servers: &'a [Server], host: &str, port: u16) -> Option<&'a Server> {
    kept_at(servers, host, port).find(|s| s.routed())
}

/// A standalone jump is dialled directly. Its address may have acquired a
/// mandatory route after this profile was saved or imported.
pub(crate) fn requires_server_route(exit: &PublicExit, servers: &dyn ServerStore) -> Result<bool, AppError> {
    let PublicExit::Ssh(ssh) = exit else {
        return Ok(false);
    };
    if ssh.server.is_some() {
        return Ok(true);
    }
    let Some(jump) = &ssh.jump else { return Ok(false) };
    let all = servers.list().step("check the SSH jump host's current route")?;
    Ok(routed_at(&all, &jump.host, jump.port).is_some())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails by panicking")]

    use anclav_domain::{
        KeyName, ProxyNames, PublicSshExit, SSH_PORT, ServerHost, ServerId, ServerKey, ServerName, ServerUser,
    };
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;
    use crate::fakes::{FakeHost, FakeRemote, FakeSecrets, FakeServers, FakeStore, FakeVault};
    use crate::profiles::ProfileService;

    const HOST_KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";

    fn ssh_to(host: &str) -> PublicExit {
        PublicExit::Ssh(Box::new(PublicSshExit {
            host: host.into(),
            port: 22,
            user: "tunnel".into(),
            host_key: HOST_KEY.into(),
            names: ProxyNames::Proxy,
            has_passphrase: false,
            jump: None,
            server: None,
        }))
    }

    #[test]
    fn an_older_ssh_exit_names_the_kept_server_at_its_address() {
        let (store, servers) = (FakeStore::default(), FakeServers::default());
        let kept = Server::new(
            ServerId::try_from("00000000000000aa").unwrap(),
            ServerName::try_from("box").unwrap(),
            ServerHost::try_from("box.example.com").unwrap(),
            SSH_PORT,
            ServerUser::try_from("me").unwrap(),
            ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
        );
        servers.save(&kept).unwrap();
        let vault = FakeVault::default();
        let profiles = ProfileService::new(&store, &FakeHost, &vault);
        let mut to_box = profiles.create("ToBox", &mut StdRng::seed_from_u64(1)).unwrap();
        to_box.exit = ssh_to("Box.Example.com");
        store.save(&to_box).unwrap();
        let mut elsewhere = profiles
            .create("Elsewhere", &mut StdRng::seed_from_u64(2))
            .unwrap();
        elsewhere.exit = ssh_to("other.example.com");
        store.save(&elsewhere).unwrap();
        let mut via = profiles.create("Via", &mut StdRng::seed_from_u64(3)).unwrap();
        via.exit = ssh_to("box.example.com");
        if let (PublicExit::Ssh(target), PublicExit::Ssh(jump)) =
            (&mut via.exit, ssh_to("bastion.example.com"))
        {
            target.jump = Some(Box::new(anclav_domain::PublicSshJumpHost {
                host: jump.host,
                port: jump.port,
                user: jump.user,
                host_key: jump.host_key,
                has_passphrase: jump.has_passphrase,
            }));
        }
        store.save(&via).unwrap();
        let (remote, vault) = (FakeRemote::default(), FakeSecrets::default());
        let svc = ServersService {
            profiles: &store,
            servers: &servers,
            remote: &remote,
            vault: &vault,
        };
        assert_eq!(svc.link_ssh_exits().unwrap(), 1);
        let linked = store.load(&to_box.id).unwrap().unwrap();
        assert!(matches!(&linked.exit, PublicExit::Ssh(s) if s.server.as_ref() == Some(&kept.id)));
        assert_eq!(store.load(&via.id).unwrap().unwrap().exit, via.exit);
        let other = store.load(&elsewhere.id).unwrap().unwrap();
        assert!(matches!(&other.exit, PublicExit::Ssh(s) if s.server.is_none()));
        assert_eq!(svc.link_ssh_exits().unwrap(), 0, "once is enough");
    }

    #[test]
    fn the_same_address_kept_twice_goes_by_its_pinned_key_then_by_a_route() {
        let at = |id: &str| {
            Server::new(
                ServerId::try_from(id).unwrap(),
                ServerName::try_from(id).unwrap(),
                ServerHost::try_from("box.example.com").unwrap(),
                SSH_PORT,
                ServerUser::try_from("me").unwrap(),
                ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
            )
        };
        let direct = at("00000000000000d1");
        let mut routed = at("00000000000000d2");
        routed.route = "socks5://127.0.0.1:1080"
            .parse::<anclav_domain::Exit>()
            .unwrap()
            .split()
            .0;
        let servers = [direct.clone(), routed.clone()];
        let none = |_: &ServerId| None;
        let found = kept_for(&servers, "box.example.com", 22, Some("SHA256:x"), none).unwrap();
        assert_eq!(
            found.id, routed.id,
            "never the direct one when a routed one is there"
        );
        let pinned_direct = |id: &ServerId| (id == &direct.id).then(|| "SHA256:x".to_owned());
        let found = kept_for(&servers, "box.example.com", 22, Some("SHA256:x"), pinned_direct).unwrap();
        assert_eq!(found.id, direct.id, "the one whose key the exit pinned");
        assert_eq!(
            routed_at(&servers, "BOX.example.com", 22).map(|s| &s.id),
            Some(&routed.id)
        );
        assert!(routed_at(&[direct], "box.example.com", 22).is_none());
        assert!(kept_for(&servers, "box.example.com", 2222, None, none).is_none());
    }

    #[test]
    fn routed_at_matches_non_canonical_ipv6_and_ipv4_mapped_literals() {
        let mk = |id: &str, host: &str| {
            let mut srv = Server::new(
                ServerId::try_from(id).unwrap(),
                ServerName::try_from(id).unwrap(),
                ServerHost::try_from(host).unwrap(),
                SSH_PORT,
                ServerUser::try_from("me").unwrap(),
                ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
            );
            srv.route = "socks5://127.0.0.1:1080"
                .parse::<anclav_domain::Exit>()
                .unwrap()
                .split()
                .0;
            srv
        };
        let v6 = mk("00000000000000a6", "2001:db8::1");
        let v4 = mk("00000000000000b4", "198.51.100.10");
        let servers = [v6.clone(), v4.clone()];
        assert_eq!(
            routed_at(&servers, "2001:0db8::1", 22).map(|s| &s.id),
            Some(&v6.id)
        );
        assert_eq!(
            routed_at(&servers, "::ffff:198.51.100.10", 22).map(|s| &s.id),
            Some(&v4.id)
        );
    }
}
