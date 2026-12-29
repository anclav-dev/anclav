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
        jump: None,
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
    let kept_key = "-----BEGIN OPENSSH PRIVATE KEY-----\nkept\n-----END OPENSSH PRIVATE KEY-----\n";
    let w = World::new("root", "root=login\nopenssh=OpenSSH_9.6p1\n");
    let current = ssh_exit(TUNNEL_USER, kept_key);
    for _ in 0..3 {
        let kept = w
            .service()
            .exit_key(&w.srv.id, ExitFor::Server, &current)
            .unwrap();
        assert_eq!(kept.key.0, kept_key);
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

const EXIT_KEY_PEM: &str = "-----BEGIN OPENSSH PRIVATE KEY-----\n\
b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAMwAAAAtzc2gtZWQyNTUxOQAAACDqu29J+atWSvMlXUF9R9F98Fdsic1tG6uyXD+ptrk9GgAAAA9wcml2YXRlIHNlY3Rpb24=\n\
-----END OPENSSH PRIVATE KEY-----\n";

#[derive(Default)]
struct RecordingRemote {
    inner: FakeRemote,
    connected: std::cell::RefCell<Vec<ServerId>>,
    host_keys: std::cell::RefCell<std::collections::BTreeMap<ServerId, String>>,
}

impl RemoteHost for RecordingRemote {
    fn own_keys(&self) -> crate::ports::PortResult<Vec<KeyName>> {
        self.inner.own_keys()
    }
    fn new_key(&self) -> crate::ports::PortResult<crate::ports::NewKey> {
        self.inner.new_key()
    }
    fn connect(&self, server: &Server, secrets: &ServerSecrets) -> crate::ports::PortResult<()> {
        self.connected.borrow_mut().push(server.id.clone());
        self.inner.connect(server, secrets)
    }
    fn exec(
        &self,
        server: &Server,
        command: &str,
        stdin: &[u8],
        limit: Duration,
    ) -> crate::ports::PortResult<Ran> {
        self.inner.exec(server, command, stdin, limit)
    }
    fn upload(
        &self,
        server: &Server,
        local: &std::path::Path,
        remote: &str,
        sha256: &str,
        sent: &mut dyn FnMut(u64),
    ) -> crate::ports::PortResult<()> {
        self.inner.upload(server, local, remote, sha256, sent)
    }
    fn forward(
        &self,
        server: &Server,
        local: &std::path::Path,
        remote: &str,
    ) -> crate::ports::PortResult<()> {
        self.inner.forward(server, local, remote)
    }
    fn disconnect(&self, id: &ServerId) -> crate::ports::PortResult<()> {
        self.inner.disconnect(id)
    }
    fn host_key(&self, id: &ServerId) -> crate::ports::PortResult<Option<crate::ports::HostKey>> {
        Ok(self.host_keys.borrow().get(id).map(|fp| crate::ports::HostKey {
            kind: "ssh-ed25519".into(),
            fingerprint: fp.clone(),
        }))
    }
}

fn server_with_id(id: &str, routed: bool) -> Server {
    let mut srv = Server::new(
        ServerId::try_from(id).unwrap(),
        ServerName::try_from(id).unwrap(),
        ServerHost::try_from("box.example.com").unwrap(),
        SSH_PORT,
        ServerUser::try_from("root").unwrap(),
        ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
    );
    if routed {
        srv.route = "socks5://127.0.0.1:1080".parse::<Exit>().unwrap().split().0;
    }
    srv
}

#[test]
fn retire_exit_key_uses_named_server_and_prefers_routed_when_unnamed() {
    assert!(exit_key_public(EXIT_KEY_PEM).is_some());
    let direct = server_with_id("00000000000000d1", false);
    let routed = server_with_id("00000000000000d2", true);
    let profiles = FakeStore::default();
    let servers = FakeServers::default();
    // Unrouted server appears first with the exact same host:port.
    servers.save(&direct).unwrap();
    servers.save(&routed).unwrap();
    let vault = FakeSecrets::default();
    for srv in [&direct, &routed] {
        vault
            .set(
                &srv.id,
                &ServerSecrets {
                    key: Some(PrivateKey(LOGIN_KEY.into())),
                    ..ServerSecrets::default()
                },
            )
            .unwrap();
    }
    let remote = RecordingRemote::default();
    *remote.inner.exit_probe.borrow_mut() = "root=login\nopenssh=OpenSSH_9.6p1\n".into();
    let svc = ServersService {
        profiles: &profiles,
        servers: &servers,
        remote: &remote,
        vault: &vault,
    };

    let make_old = |server_id: Option<ServerId>| {
        Exit::Ssh(Box::new(SshExit {
            host: "box.example.com".into(),
            port: 22,
            user: TUNNEL_USER.into(),
            host_key: HOST_KEY.into(),
            names: ProxyNames::Proxy,
            private_key: EXIT_KEY_PEM.into(),
            passphrase: None,
            jump: None,
            server: server_id,
        }))
    };

    // (a) Named routed server is always chosen, even if direct appears first and shares a fingerprint.
    let old_named = make_old(Some(routed.id.clone()));
    let fp = match &old_named {
        Exit::Ssh(s) => s.fingerprint(),
        _ => unreachable!(),
    };
    remote.host_keys.borrow_mut().insert(direct.id.clone(), fp);
    svc.retire_exit_key(&old_named, &Exit::None).unwrap();
    assert_eq!(*remote.connected.borrow(), vec![routed.id.clone()]);

    // Named server missing: never falls back to a direct server at the same host:port.
    remote.connected.borrow_mut().clear();
    let missing = ServerId::try_from("00000000000000ff").unwrap();
    svc.retire_exit_key(&make_old(Some(missing)), &Exit::None)
        .unwrap();
    assert!(remote.connected.borrow().is_empty());

    // (b) Unnamed legacy SSH exit prefers the routed server over direct via `kept_for`.
    remote.host_keys.borrow_mut().clear();
    svc.retire_exit_key(&make_old(None), &Exit::None).unwrap();
    assert_eq!(*remote.connected.borrow(), vec![routed.id]);
}
