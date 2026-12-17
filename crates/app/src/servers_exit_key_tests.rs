use anclav_domain::{
    KeyName, PrivateKey, ProxyNames, SSH_PORT, Server, ServerHost, ServerKey, ServerName, ServerSecrets,
    ServerUser,
};

use super::*;
use crate::fakes::{FakeRemote, FakeSecrets, FakeServers, FakeStore};

const LOGIN_KEY: &str = "-----BEGIN OPENSSH PRIVATE KEY-----\nlogin\n-----END OPENSSH PRIVATE KEY-----\n";
const HOST_KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOq7b0n5q1ZK8yVdQX1H0X3wV2yJzW0bq7JcP6m2uT0a";

fn server(user: &str, key: ServerKey) -> Server {
    Server::new(
        ServerId::try_from("0123456789abcdef").unwrap(),
        ServerName::try_from("box").unwrap(),
        ServerHost::try_from("box.example.com").unwrap(),
        SSH_PORT,
        ServerUser::try_from(user).unwrap(),
        key,
    )
}

struct World {
    srv: Server,
    profiles: FakeStore,
    servers: FakeServers,
    vault: FakeSecrets,
    remote: FakeRemote,
}

impl World {
    fn new(user: &str, probe: &str) -> Self {
        let srv = server(user, ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()));
        let servers = FakeServers::default();
        servers.save(&srv).unwrap();
        let vault = FakeSecrets::default();
        vault
            .set(
                &srv.id,
                &ServerSecrets {
                    key: Some(PrivateKey(LOGIN_KEY.into())),
                    ..ServerSecrets::default()
                },
            )
            .unwrap();
        let remote = FakeRemote::default();
        *remote.exit_probe.borrow_mut() = probe.to_owned();
        Self {
            srv,
            profiles: FakeStore::default(),
            servers,
            vault,
            remote,
        }
    }

    fn service(&self) -> ServersService<'_, FakeStore, FakeServers, FakeRemote, FakeSecrets> {
        ServersService {
            profiles: &self.profiles,
            servers: &self.servers,
            remote: &self.remote,
            vault: &self.vault,
        }
    }

    /// The commands run on the server after the probe.
    fn changes(&self) -> Vec<(String, String)> {
        self.remote
            .commands
            .borrow()
            .iter()
            .filter(|(c, _)| c != EXIT_KEY_PROBE)
            .cloned()
            .collect()
    }
}

fn ssh_exit(user: &str, key: &str) -> Exit {
    Exit::Ssh(Box::new(SshExit {
        host: "box.example.com".into(),
        port: 22,
        user: user.into(),
        host_key: HOST_KEY.into(),
        names: ProxyNames::Proxy,
        private_key: key.to_owned(),
        passphrase: None,
        server: None,
    }))
}

#[test]
fn where_root_runs_the_exit_key_belongs_to_the_tunnel_user_never_the_login() {
    for (user, probe, prefix) in [
        ("root", "root=login\nopenssh=OpenSSH_9.6p1\n", "sh -c '"),
        ("admin", "root=sudo\nopenssh=OpenSSH_9.6p1\n", "sudo -n sh -c '"),
    ] {
        let w = World::new(user, probe);
        for exit_for in [ExitFor::Server, ExitFor::ThisComputer] {
            let made = w.service().exit_key(&w.srv.id, exit_for, &Exit::None).unwrap();
            assert_eq!(made.user, TUNNEL_USER);
            assert_ne!(made.key.0, LOGIN_KEY);
        }
        let changes = w.changes();
        let (command, stdin) = &changes[0];
        assert_eq!(command, &format!("{prefix}{}'", tunnel_key_script()));
        let public = w.remote.new_key().unwrap().public;
        assert_eq!(
            stdin,
            &format!(
                "add\n{p}\nrestrict,port-forwarding,permitlisten=\"127.0.0.1:1\",command=\"/bin/false\" {p} exit-key\n",
                p = public.as_str()
            )
        );
        assert_eq!(
            w.vault.get(&w.srv.id).unwrap().key,
            Some(PrivateKey(LOGIN_KEY.into())),
            "the server's own secrets are left as they were"
        );
    }
}

#[test]
fn without_root_the_login_keeps_the_key_for_profiles_on_this_computer_only() {
    let w = World::new("dev", "root=none\nopenssh=OpenSSH_7.4p1\n");
    let refused = w
        .service()
        .exit_key(&w.srv.id, ExitFor::Server, &Exit::None)
        .unwrap_err();
    assert!(
        matches!(&refused, AppError::ExitKeyStaysHere { server } if server == "box"),
        "{refused:?}"
    );
    assert!(w.changes().is_empty(), "nothing was allowed");

    let here = w
        .service()
        .exit_key(&w.srv.id, ExitFor::ThisComputer, &Exit::None)
        .unwrap();
    assert_eq!(here.user, "dev");
    let changes = w.changes();
    assert_eq!(changes[0].0, format!("sh -c '{}'", install_exit_key_script()));
    assert!(changes[0].1.ends_with(" anclav-exit\n") && !changes[0].1.contains("permitlisten"));

    // That key never serves a profile on a server, even once saved.
    let saved = ssh_exit("dev", &here.key.0);
    assert!(w.service().exit_key(&w.srv.id, ExitFor::Server, &saved).is_err());
}

#[test]
fn saving_the_same_exit_again_keeps_its_key_and_adds_nothing() {
    let w = World::new("root", "root=login\nopenssh=OpenSSH_9.6p1\n");
    let current = ssh_exit(TUNNEL_USER, "-----BEGIN OPENSSH PRIVATE KEY-----\nkept\n");
    for _ in 0..3 {
        let kept = w
            .service()
            .exit_key(&w.srv.id, ExitFor::Server, &current)
            .unwrap();
        assert_eq!(kept.key.0, "-----BEGIN OPENSSH PRIVATE KEY-----\nkept\n");
    }
    assert!(
        w.remote.commands.borrow().is_empty(),
        "nothing asked of the server"
    );
}

#[test]
fn a_server_that_refuses_the_exit_key_gives_no_key() {
    let w = World::new("root", "root=login\n");
    *w.remote.fails.borrow_mut() = Some(("exit-key".into(), "Read-only file system".into()));
    let err = w
        .service()
        .exit_key(&w.srv.id, ExitFor::Server, &Exit::None)
        .unwrap_err();
    assert!(
        matches!(&err, AppError::ServerPartFailed { said, .. } if said == "Read-only file system"),
        "{err:?}"
    );
}
