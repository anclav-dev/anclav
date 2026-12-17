//! Dedicated `anclav` user onboarding for `root` servers (ADR 0019, Phase 8).
//!
//! Connects as `root`, runs the POSIX setup script with the single validated
//! OpenSSH public key piped on `stdin`, closes the `root` `ControlMaster`,
//! updates the server record to log in as `anclav`, and re-checks the server.

use anclav_domain::{
    DEDICATED_SERVER_USER, Server, ServerError, ServerHealth, ServerId, ServerKey, ServerUser,
    parse_authorized_key_line, setup_dedicated_user_script,
};

use std::time::Duration;

use crate::error::{AppError, StepExt};
use crate::ports::{ProfileStore, RemoteHost, ServerStore, ServerVault};
use crate::servers::ServersService;

/// Making the user, its home and its key takes seconds; a server that hangs
/// on it (a hung home) fails the step instead of holding it.
const USER_SETUP_LIMIT: Duration = Duration::from_secs(2 * 60);

impl<P: ProfileStore, S: ServerStore, R: RemoteHost, K: ServerVault> ServersService<'_, P, S, R, K> {
    /// Creates the dedicated `anclav` user on a server configured as `root`,
    /// installs only this server's public key into `~anclav/.ssh/authorized_keys`,
    /// closes the `root` connection, updates the server's user to `anclav`, and
    /// checks the server under `anclav`.
    pub fn setup_dedicated_user(&self, id: &ServerId) -> Result<Server, AppError> {
        let server = self.get(id)?;
        if !server.is_root() {
            return Err(AppError::Server(ServerError::User));
        }
        self.refuse_in_use(&server)?;
        let raw_key = match &server.key {
            ServerKey::Keychain(public) => public.as_str().to_owned(),
            ServerKey::Own(name) => self
                .remote
                .own_public_key(name)
                .step("read the server's public key")?,
        };
        let public_key = parse_authorized_key_line(&raw_key)?;
        let secrets = self.vault.get(id).step("read the server's secrets")?;
        self.remote
            .connect(&server, &secrets)
            .step("connect to the server as root")?;
        let command = format!("sh -c '{}'", setup_dedicated_user_script());
        let stdin = format!("{public_key}\n");
        let ran = self
            .remote
            .exec(&server, &command, stdin.as_bytes(), USER_SETUP_LIMIT)
            .step("create the anclav user")?;
        if ran.code != Some(0) {
            let said = match ran.stderr.trim() {
                "" => match ran.code {
                    Some(code) => format!("it ended with code {code}"),
                    None => "it was stopped by a signal".to_owned(),
                },
                words => words.to_owned(),
            };
            return Err(AppError::ServerPartFailed {
                server: server.name.to_string(),
                step: "creating the anclav user",
                said,
            });
        }
        self.remote.disconnect(id).step("close the root connection")?;
        let user = ServerUser::try_from(DEDICATED_SERVER_USER)?;
        self.change(id, |kept| {
            kept.user = user.clone();
            kept.health = ServerHealth::Unchecked;
        })?;
        self.check(id)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::Path;

    use anclav_domain::{
        KeyName, PROBE, PublicKey, SSH_PORT, ServerFacts, ServerHop, ServerHost, ServerName, ServerSecrets,
    };

    use super::*;
    use crate::fakes::{FakeSecrets, FakeServers, FakeStore};
    use crate::ports::{HostKey, NewKey, PortResult, Ran, Unreached};

    const GOOD_PROBE: &str = "os=Linux\nmachine=aarch64\nkernel=6.15.0\nkvm=usable\n\
                              free_kib=209715200\nsystemd_user=yes\ngocryptfs=yes\nlinger=yes\n";
    const SAMPLE_KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIA+/=";

    #[derive(Default)]
    struct OnboardingRemote {
        own_pub: RefCell<Option<Result<String, String>>>,
        connects: RefCell<Vec<String>>,
        disconnects: RefCell<Vec<ServerId>>,
        execs: RefCell<Vec<(String, String, String)>>,
        setup_fail: RefCell<Option<String>>,
        fail_root_connect: RefCell<bool>,
        fail_anclav_check: RefCell<Option<String>>,
    }

    impl RemoteHost for OnboardingRemote {
        fn own_keys(&self) -> PortResult<Vec<KeyName>> {
            Ok(vec![KeyName::try_from("id_ed25519")?])
        }
        fn own_public_key(&self, _name: &KeyName) -> PortResult<String> {
            match self.own_pub.borrow().clone() {
                Some(Ok(key)) => Ok(key),
                Some(Err(msg)) => Err(msg.into()),
                None => Err("no key configured".into()),
            }
        }
        fn new_key(&self) -> PortResult<NewKey> {
            Err("unused".into())
        }
        fn connect(&self, server: &Server, _: &ServerSecrets) -> PortResult<()> {
            self.connects.borrow_mut().push(server.user.to_string());
            if server.is_root() && *self.fail_root_connect.borrow() {
                return Err(Box::new(Unreached {
                    hop: ServerHop::Server,
                    reason: "Permission denied (publickey)".into(),
                }));
            }
            if !server.is_root()
                && let Some(reason) = self.fail_anclav_check.borrow().clone()
            {
                return Err(Box::new(Unreached {
                    hop: ServerHop::Server,
                    reason,
                }));
            }
            Ok(())
        }
        fn exec(&self, server: &Server, command: &str, stdin: &[u8], _: Duration) -> PortResult<Ran> {
            let body = String::from_utf8_lossy(stdin).into_owned();
            self.execs
                .borrow_mut()
                .push((server.user.to_string(), command.to_owned(), body.clone()));
            if command == "sh -s" && body.ends_with(PROBE) {
                return Ok(Ran {
                    code: Some(0),
                    stdout: GOOD_PROBE.as_bytes().to_vec(),
                    stderr: String::new(),
                });
            }
            if let Some(err) = self.setup_fail.borrow().clone() {
                return Ok(Ran {
                    code: Some(1),
                    stdout: Vec::new(),
                    stderr: err,
                });
            }
            Ok(Ran {
                code: Some(0),
                stdout: Vec::new(),
                stderr: String::new(),
            })
        }
        fn upload(&self, _: &Server, _: &Path, _: &str, _: &str, _: &mut dyn FnMut(u64)) -> PortResult<()> {
            Ok(())
        }
        fn forward(&self, _: &Server, _: &Path, _: &str) -> PortResult<()> {
            Ok(())
        }
        fn disconnect(&self, id: &ServerId) -> PortResult<()> {
            self.disconnects.borrow_mut().push(id.clone());
            Ok(())
        }
        fn host_key(&self, _: &ServerId) -> PortResult<Option<HostKey>> {
            Ok(None)
        }
    }

    struct Harness {
        profiles: FakeStore,
        servers: FakeServers,
        remote: OnboardingRemote,
        vault: FakeSecrets,
    }

    impl Harness {
        fn new() -> Self {
            let remote = OnboardingRemote::default();
            *remote.own_pub.borrow_mut() = Some(Ok(format!("{SAMPLE_KEY} alice@host.local\n")));
            Self {
                profiles: FakeStore::default(),
                servers: FakeServers::default(),
                remote,
                vault: FakeSecrets::default(),
            }
        }

        fn svc(&self) -> ServersService<'_, FakeStore, FakeServers, OnboardingRemote, FakeSecrets> {
            ServersService {
                profiles: &self.profiles,
                servers: &self.servers,
                remote: &self.remote,
                vault: &self.vault,
            }
        }

        fn save_server(&self, user: &str, key: ServerKey, checked: bool) -> ServerId {
            let mut s = Server::new(
                ServerId::try_from("0011223344556677").unwrap(),
                ServerName::try_from("root-box").unwrap(),
                ServerHost::try_from("box.example.com").unwrap(),
                SSH_PORT,
                ServerUser::try_from(user).unwrap(),
                key,
            );
            if checked {
                s.health = ServerHealth::Checked {
                    facts: ServerFacts::parse(GOOD_PROBE),
                };
            }
            self.servers.save(&s).unwrap();
            s.id
        }
    }

    #[test]
    fn root_server_allows_profile_placement_while_remaining_eligible_for_onboarding() {
        let h = Harness::new();
        let id = h.save_server(
            "root",
            ServerKey::Keychain(PublicKey::try_from(SAMPLE_KEY).unwrap()),
            true,
        );
        assert!(h.svc().get(&id).unwrap().is_root());
        assert_eq!(
            h.svc().place(&id).unwrap(),
            anclav_domain::Location::Server(id.clone())
        );
        assert_eq!(
            h.svc().place_encrypted(&id).unwrap(),
            anclav_domain::Location::Server(id)
        );
    }

    #[test]
    fn setup_dedicated_user_switches_own_key_server_to_anclav_and_checks() {
        let h = Harness::new();
        let id = h.save_server(
            "root",
            ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
            false,
        );
        let updated = h.svc().setup_dedicated_user(&id).unwrap();

        assert_eq!(updated.user.as_str(), "anclav");
        assert!(!updated.is_root());
        assert!(updated.usable());
        assert_eq!(*h.remote.connects.borrow(), vec!["root", "anclav"]);
        assert_eq!(*h.remote.disconnects.borrow(), vec![id.clone()]);

        let execs = h.remote.execs.borrow();
        assert_eq!(execs.len(), 2);
        assert_eq!(execs[0].0, "root");
        assert!(execs[0].1.starts_with("sh -c '"));
        assert_eq!(execs[0].2, format!("{SAMPLE_KEY}\n"), "comment must be stripped");
        assert_eq!(execs[1].0, "anclav");
        assert_eq!(execs[1].1, "sh -s");
        assert_eq!(h.svc().get(&id).unwrap().user.as_str(), "anclav");
    }

    #[test]
    fn setup_dedicated_user_supports_keychain_keys() {
        let h = Harness::new();
        let key = PublicKey::try_from(SAMPLE_KEY).unwrap();
        let id = h.save_server("root", ServerKey::Keychain(key), false);
        let updated = h.svc().setup_dedicated_user(&id).unwrap();
        assert_eq!(updated.user.as_str(), "anclav");
        assert_eq!(h.remote.execs.borrow()[0].2, format!("{SAMPLE_KEY}\n"));
    }

    #[test]
    fn setup_dedicated_user_failure_paths_preserve_root_record() {
        // Non-root server is refused without connecting.
        let h = Harness::new();
        let non_root = h.save_server(
            "deploy",
            ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
            true,
        );
        assert!(matches!(
            h.svc().setup_dedicated_user(&non_root),
            Err(AppError::Server(ServerError::User))
        ));
        assert!(h.remote.connects.borrow().is_empty());

        // Missing or invalid own public key fails before connecting.
        let h = Harness::new();
        let id = h.save_server(
            "root",
            ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
            false,
        );
        *h.remote.own_pub.borrow_mut() = Some(Ok("not-a-valid-key".into()));
        assert!(matches!(
            h.svc().setup_dedicated_user(&id),
            Err(AppError::Server(ServerError::PublicKey))
        ));
        assert!(h.remote.connects.borrow().is_empty());

        // Script failure leaves server as root and reports server stderr.
        let h = Harness::new();
        let id = h.save_server(
            "root",
            ServerKey::Keychain(PublicKey::try_from(SAMPLE_KEY).unwrap()),
            false,
        );
        *h.remote.setup_fail.borrow_mut() = Some("must run on Linux\n".into());
        let err = h.svc().setup_dedicated_user(&id).unwrap_err();
        assert!(
            matches!(&err, AppError::ServerPartFailed { server, said, .. }
                if server == "root-box" && said == "must run on Linux"),
            "{err:?}"
        );
        assert!(h.svc().get(&id).unwrap().is_root());
        assert!(h.remote.disconnects.borrow().is_empty());

        // Root connect failure leaves server as root.
        let h = Harness::new();
        let id = h.save_server(
            "root",
            ServerKey::Keychain(PublicKey::try_from(SAMPLE_KEY).unwrap()),
            false,
        );
        *h.remote.fail_root_connect.borrow_mut() = true;
        assert!(h.svc().setup_dedicated_user(&id).is_err());
        assert!(h.svc().get(&id).unwrap().is_root());

        // Unreachable check as anclav still persists user=anclav with Unreachable health.
        let h = Harness::new();
        let id = h.save_server(
            "root",
            ServerKey::Keychain(PublicKey::try_from(SAMPLE_KEY).unwrap()),
            false,
        );
        *h.remote.fail_anclav_check.borrow_mut() = Some("Permission denied".into());
        let after = h.svc().setup_dedicated_user(&id).unwrap();
        assert_eq!(after.user.as_str(), "anclav");
        assert!(matches!(after.health, ServerHealth::Unreachable { .. }));
    }

    #[test]
    fn setup_dedicated_user_refuses_when_profiles_live_on_root_server() {
        use anclav_domain::Location;
        use rand::SeedableRng;
        use rand::rngs::StdRng;

        use crate::fakes::{FakeHost, FakeVault};
        use crate::profiles::ProfileService;

        let h = Harness::new();
        let id = h.save_server(
            "root",
            ServerKey::Keychain(PublicKey::try_from(SAMPLE_KEY).unwrap()),
            true,
        );
        let vault = FakeVault::default();
        let profiles = ProfileService::new(&h.profiles, &FakeHost, &vault);
        let device = profiles.draw(&mut StdRng::seed_from_u64(5));
        profiles
            .create_with(
                "RootProfile",
                device,
                profiles.new_resources(),
                Location::Server(id.clone()),
            )
            .unwrap();

        let err = h.svc().setup_dedicated_user(&id).unwrap_err();
        assert!(
            matches!(&err, AppError::ServerInUse { profiles, .. } if profiles == &["RootProfile".to_owned()]),
            "{err:?}"
        );
        assert!(h.remote.connects.borrow().is_empty());
        assert!(h.svc().get(&id).unwrap().is_root());
    }
}
