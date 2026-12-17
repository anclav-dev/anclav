//! A server reached through another of the person's servers (ADR 0019): ssh
//! connects from that server (`ssh -W`), so this one never sees this
//! computer's address. One step only (`anclav_domain::check_via`), and a
//! server others go through is not removed from under them.

use anclav_domain::{PublicExit, Server, ServerHealth, ServerId, ServerSecrets, check_via, gone_through};

use crate::error::{AppError, StepExt};
use crate::ports::{ProfileStore, RemoteHost, ServerStore, ServerVault};
use crate::servers::ServersService;

impl<P: ProfileStore, S: ServerStore, R: RemoteHost, K: ServerVault> ServersService<'_, P, S, R, K> {
    /// Reaches server `id` through server `via` from now on: its connection
    /// closes, and its own route (and that route's secrets) is dropped. The
    /// kept route is `None`, so an app without this field reaches nothing
    /// rather than the server directly. The server is to be checked again.
    pub fn set_via(&self, id: &ServerId, via: &ServerId) -> Result<Server, AppError> {
        let all = self.list()?;
        if !all.iter().any(|s| &s.id == id) {
            return Err(AppError::ServerNotFound(id.clone()));
        }
        check_via(id, via, &all)?;
        let changed = self.change_checked(id, |server, all| {
            check_via(id, via, all)?;
            server.route = PublicExit::None;
            server.via = Some(via.clone());
            server.health = ServerHealth::Unchecked;
            Ok(())
        })?;
        let mut secrets = self.vault.get(id).step("read the server's secrets")?;
        secrets.route = ServerSecrets::default().route;
        self.vault
            .set(id, &secrets)
            .step("keep the server's secrets in the Keychain")?;
        // Only once the new way is kept: a connection opened meanwhile is closed.
        self.remote.disconnect(id).step("close the connection")?;
        Ok(changed)
    }

    /// [`AppError::ServerIsVia`] while other servers are reached through `server`.
    pub(crate) fn refuse_via_use(&self, server: &Server) -> Result<(), AppError> {
        let through = gone_through(&server.id, &self.list()?);
        if through.is_empty() {
            return Ok(());
        }
        Err(AppError::ServerIsVia {
            server: server.name.to_string(),
            servers: through,
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails by panicking")]

    use anclav_domain::{
        EntryRoute, KeyName, SSH_PORT, ServerError, ServerHost, ServerKey, ServerName, ServerUser,
    };

    use super::*;
    use crate::fakes::{FakeRemote, FakeSecrets, FakeServers, FakeStore};

    fn server(id: &str, name: &str) -> Server {
        Server::new(
            ServerId::try_from(id).unwrap(),
            ServerName::try_from(name).unwrap(),
            ServerHost::try_from("203.0.113.5").unwrap(),
            SSH_PORT,
            ServerUser::try_from("me").unwrap(),
            ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
        )
    }

    #[test]
    fn a_server_goes_through_another_and_that_one_stays_while_used() {
        let servers = FakeServers::default();
        let (a, b) = (server("00000000000000aa", "a"), server("00000000000000bb", "b"));
        let mut proxied = a.clone();
        proxied.route = "socks5://127.0.0.1:1080"
            .parse::<anclav_domain::Exit>()
            .unwrap()
            .split()
            .0;
        servers.save(&proxied).unwrap();
        servers.save(&b).unwrap();
        let (profiles, remote, vault) = (
            FakeStore::default(),
            FakeRemote::default(),
            FakeSecrets::default(),
        );
        let svc = ServersService {
            profiles: &profiles,
            servers: &servers,
            remote: &remote,
            vault: &vault,
        };

        let set = svc.set_via(&a.id, &b.id).unwrap();
        assert_eq!(set.via.as_ref(), Some(&b.id));
        assert_eq!(set.route, PublicExit::None, "an older app reaches nothing");
        assert!(set.routed());
        assert_eq!(set.health, ServerHealth::Unchecked);
        assert!(
            matches!(svc.set_via(&b.id, &a.id), Err(AppError::Server(ServerError::Via))),
            "no loop"
        );
        assert!(matches!(
            svc.remove(&b.id, &EntryRoute::Off),
            Err(AppError::ServerIsVia { servers, .. }) if servers == vec!["a".to_owned()]
        ));

        let direct = svc.set_route(&a.id, &anclav_domain::Exit::System).unwrap();
        assert_eq!(direct.via, None, "another route ends going through b");
        svc.remove(&b.id, &EntryRoute::Off).unwrap();
    }

    #[test]
    fn a_new_server_can_go_through_a_kept_one_only() {
        use rand::SeedableRng;
        let servers = FakeServers::default();
        let b = server("00000000000000bb", "b");
        servers.save(&b).unwrap();
        let (profiles, remote, vault) = (
            FakeStore::default(),
            FakeRemote::default(),
            FakeSecrets::default(),
        );
        let svc = ServersService {
            profiles: &profiles,
            servers: &servers,
            remote: &remote,
            vault: &vault,
        };
        let new = |via: &str| crate::servers::NewServer {
            name: "far".into(),
            host: "198.51.100.7".into(),
            port: 22,
            user: "me".into(),
            key: crate::servers::KeyChoice::Own("id_ed25519".into()),
            route: anclav_domain::Exit::System,
            via: Some(ServerId::try_from(via).unwrap()),
        };
        let mut rng = rand::rngs::StdRng::seed_from_u64(9);
        let far = svc.add(new("00000000000000bb"), &mut rng).unwrap();
        assert_eq!((far.route, far.via), (PublicExit::None, Some(b.id.clone())));
        assert!(matches!(
            svc.add(new("00000000000000cc"), &mut rng),
            Err(AppError::Server(ServerError::Via))
        ));
        assert_eq!(svc.list().unwrap().len(), 2, "a refused one is not kept");
    }
}
