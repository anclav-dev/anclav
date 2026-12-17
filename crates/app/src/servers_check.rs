//! A server's check, and changing a kept server without writing over a change
//! another thread or process saved meanwhile.

use anclav_domain::{
    PROBE_LIMIT, Server, ServerError, ServerFacts, ServerHealth, ServerHop, ServerId, probe,
};

use crate::error::{AppError, StepExt};
use crate::ports::{ProfileStore, RemoteHost, ServerStore, ServerVault, Unreached};
use crate::servers::ServersService;

impl<P: ProfileStore, S: ServerStore, R: RemoteHost, K: ServerVault> ServersService<'_, P, S, R, K> {
    /// Logs in and reads what the server can do; the result is kept with it.
    /// Not getting in is a result too (its health says why), not an error.
    pub fn check(&self, id: &ServerId) -> Result<Server, AppError> {
        let server = self.get(id)?;
        let secrets = self.vault.get(id).step("read the server's secrets")?;
        let probed = self.remote.connect(&server, &secrets).and_then(|()| {
            self.remote.exec(
                &server,
                "sh -s",
                probe(server.folder.as_ref()).as_bytes(),
                PROBE_LIMIT,
            )
        });
        let health = match probed {
            Ok(ran) if ran.code == Some(0) => ServerHealth::Checked {
                facts: ServerFacts::parse(&String::from_utf8_lossy(&ran.stdout)),
            },
            Ok(ran) => ServerHealth::Unreachable {
                hop: ServerHop::Server,
                reason: ran.stderr.trim().to_owned(),
            },
            Err(e) => match e.downcast::<Unreached>() {
                Ok(why) => ServerHealth::Unreachable {
                    hop: why.hop,
                    reason: why.reason,
                },
                Err(e) => return Err(e).step("check the server"),
            },
        };
        // The probe took its time on the network: its result is kept only while
        // the server is reached the way it was probed. A route, host, user or
        // key changed meanwhile left it unchecked, and so it stays.
        self.change(id, |kept| {
            if !reached_the_same_way(kept, &server) {
                return;
            }
            if let ServerHealth::Checked { facts } = &health {
                kept.arch = facts.arch();
            }
            kept.health = health.clone();
        })
    }

    /// Changes only what `change` sets, on the server as it is kept now (see
    /// [`ServerStore::update`]).
    pub(crate) fn change(
        &self,
        id: &ServerId,
        mut change: impl FnMut(&mut Server),
    ) -> Result<Server, AppError> {
        self.servers
            .update(id, &mut change)
            .step("save the server")?
            .ok_or_else(|| AppError::ServerNotFound(id.clone()))
    }

    /// Changes server `id` as `change` sets, checked against every kept server
    /// under the store's lock: a refusal leaves everything as it was.
    pub(crate) fn change_checked(
        &self,
        id: &ServerId,
        mut change: impl FnMut(&mut Server, &[Server]) -> Result<(), ServerError>,
    ) -> Result<Server, AppError> {
        let mut outcome: Option<Result<Server, AppError>> = None;
        self.servers
            .update_all(&mut |all| {
                let kept = all.clone();
                let Some(server) = all.iter_mut().find(|s| &s.id == id) else {
                    outcome = Some(Err(AppError::ServerNotFound(id.clone())));
                    return false;
                };
                match change(server, &kept) {
                    Ok(()) => {
                        outcome = Some(Ok(server.clone()));
                        true
                    }
                    Err(e) => {
                        outcome = Some(Err(e.into()));
                        false
                    }
                }
            })
            .step("save the server")?;
        outcome.unwrap_or_else(|| Err(AppError::ServerNotFound(id.clone())))
    }
}

/// Whether `now` is reached as `then` was: the same address, user, key, route
/// and folder there.
fn reached_the_same_way(now: &Server, then: &Server) -> bool {
    (
        &now.host,
        now.port,
        &now.user,
        &now.key,
        &now.route,
        &now.via,
        &now.folder,
    ) == (
        &then.host,
        then.port,
        &then.user,
        &then.key,
        &then.route,
        &then.via,
        &then.folder,
    )
}

#[cfg(test)]
mod tests {
    use anclav_domain::{
        KeyName, ProxyNames, PublicExit, PublicProxy, SSH_PORT, ServerHost, ServerKey, ServerName, ServerUser,
    };

    use super::*;
    use crate::fakes::{FakeRemote, FakeSecrets, FakeServers, FakeStore};
    use crate::ports::PortResult;

    /// A store where another process saves `meanwhile` while this one's check
    /// is out on the network: right before this one's write lands.
    struct Racing {
        kept: FakeServers,
        meanwhile: fn(&mut Server),
    }

    impl Racing {
        fn other_process_saves(&self) {
            let mut all = self.kept.0.borrow_mut();
            for s in all.iter_mut() {
                (self.meanwhile)(s);
            }
        }
    }

    impl ServerStore for Racing {
        fn list(&self) -> PortResult<Vec<Server>> {
            self.kept.list()
        }
        fn save(&self, server: &Server) -> PortResult<()> {
            self.other_process_saves();
            self.kept.save(server)
        }
        fn update(&self, id: &ServerId, change: &mut dyn FnMut(&mut Server)) -> PortResult<Option<Server>> {
            self.other_process_saves();
            self.kept.update(id, change)
        }
        fn delete(&self, id: &ServerId) -> PortResult<()> {
            self.kept.delete(id)
        }
    }

    fn checked_after(meanwhile: fn(&mut Server)) -> Server {
        let server = Server::new(
            ServerId::try_from("0123456789abcdef").unwrap(),
            ServerName::try_from("box").unwrap(),
            ServerHost::try_from("box.example.com").unwrap(),
            SSH_PORT,
            ServerUser::try_from("deploy").unwrap(),
            ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
        );
        let store = Racing {
            kept: FakeServers(std::cell::RefCell::new(vec![server.clone()])),
            meanwhile,
        };
        let remote = FakeRemote::default();
        *remote.probe.borrow_mut() = "os=Linux\nmachine=x86_64\nkvm=usable\n".into();
        let svc = ServersService {
            profiles: &FakeStore::default(),
            servers: &store,
            remote: &remote,
            vault: &FakeSecrets::default(),
        };
        let answered = svc.check(&server.id).unwrap();
        let kept = store.kept.list().unwrap().remove(0);
        assert_eq!(answered, kept, "the check answers with what is kept");
        kept
    }

    fn hop() -> PublicExit {
        PublicExit::Socks5(PublicProxy {
            host: "10.0.0.9".to_owned(),
            port: 1080,
            user: None,
            names: ProxyNames::default(),
        })
    }

    #[test]
    fn a_route_chosen_during_a_check_is_kept_and_left_unchecked() {
        let kept = checked_after(|s| {
            s.route = hop();
            s.health = ServerHealth::Unchecked;
        });
        assert_eq!(kept.route, hop(), "the check wrote its older copy back");
        assert_eq!(kept.health, ServerHealth::Unchecked, "a check of the old route");
    }

    #[test]
    fn a_setting_changed_during_a_check_is_kept_beside_its_result() {
        let kept = checked_after(|s| s.auto_start = false);
        assert!(!kept.auto_start, "the check wrote its older copy back");
        assert!(matches!(kept.health, ServerHealth::Checked { .. }));
    }
}
