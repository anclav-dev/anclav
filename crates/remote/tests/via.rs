//! A server reached through another (ADR 0019) against two real sshd: the
//! system's, as this user, each in its own temp folder. A goes through B; B's
//! route is changed while A is open (the app keeps it first, then closes B,
//! and with B everything going through it); A is then reached only the way B
//! is kept now, and fails closed when that way is gone. Skipped where there is
//! no sshd.

#![cfg(target_os = "macos")]
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

mod support;

use std::num::NonZeroU16;
use std::sync::atomic::Ordering;
use std::time::Duration;

use anclav_app::{AdapterError, RemoteHost, ServerStore, ServerVault, Unreached};
use anclav_domain::{
    Exit, PublicExit, Server, ServerHop, ServerHost, ServerId, ServerKey, ServerName, ServerSecrets,
    ServerUser,
};
use anclav_remote::SshRemote;
use support::{Kept, Socks, Sshd, pipe, user};

const LIMIT: Duration = Duration::from_secs(60);

/// Both servers take the same key (the app's, from memory).
struct Same(ServerSecrets);

impl ServerVault for Same {
    fn get(&self, _: &ServerId) -> Result<ServerSecrets, AdapterError> {
        Ok(self.0.clone())
    }
    fn set(&self, _: &ServerId, _: &ServerSecrets) -> Result<(), AdapterError> {
        Ok(())
    }
}

fn server(id: &str, host: &str, port: u16, public: &anclav_domain::PublicKey) -> Server {
    Server::new(
        ServerId::try_from(id).unwrap(),
        ServerName::try_from(id).unwrap(),
        ServerHost::try_from(host).unwrap(),
        NonZeroU16::new(port).unwrap(),
        ServerUser::try_from(user()).unwrap(),
        ServerKey::Keychain(public.clone()),
    )
}

fn hop(e: &AdapterError) -> ServerHop {
    match e.downcast_ref::<Unreached>() {
        Some(u) => u.hop,
        None => panic!("not unreached: {e}"),
    }
}

fn said(remote: &SshRemote, s: &Server, word: &str) -> Result<String, AdapterError> {
    let ran = remote.exec(s, &format!("echo {word}"), b"", LIMIT)?;
    Ok(String::from_utf8_lossy(&ran.stdout).trim().to_owned())
}

#[test]
fn a_server_through_another_follows_its_route_as_kept_now_and_fails_closed() {
    if !std::path::Path::new(support::SSHD).exists() {
        eprintln!("no sshd here: skipped");
        return;
    }
    // A short folder: socket paths must stay under 104 bytes.
    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let (at_a, at_b, home) = (
        dir.path().join("a"),
        dir.path().join("b"),
        dir.path().join("home"),
    );
    for d in [&at_a, &at_b, &home] {
        std::fs::create_dir_all(d).unwrap();
    }
    let data = dir.path().join("data");
    let remote = SshRemote::new(pipe(dir.path()), dir.path().join("r"), home, move |id| {
        data.join("servers").join(format!("{id}.known_hosts"))
    });
    let key = remote.new_key().unwrap();
    let secrets = ServerSecrets {
        key: Some(key.private),
        ..ServerSecrets::default()
    };
    let kept = Kept::default();
    let remote = remote.with_servers(kept.clone(), Same(secrets.clone()));
    let (sshd_a, sshd_b) = (
        Sshd::start(&at_a, key.public.as_str()),
        Sshd::start(&at_b, key.public.as_str()),
    );
    let mut b = server("00000000000000b1", "127.0.0.1", sshd_b.port, &key.public);
    let mut a = server("00000000000000a1", "127.0.0.1", sshd_a.port, &key.public);
    a.via = Some(b.id.clone());
    a.route = PublicExit::None;
    kept.save(&b).unwrap();
    kept.save(&a).unwrap();

    // 1. A through B, B reached directly: one connection to each.
    remote.connect(&a, &secrets).unwrap();
    assert_eq!(said(&remote, &a, "through").unwrap(), "through");
    assert_eq!(sshd_b.connections(), 1, "{}", sshd_b.log());
    assert_eq!(sshd_a.connections(), 1, "{}", sshd_a.log());

    // 2. B now kept behind a SOCKS proxy (saved first, then closed, as the app
    // does): A is closed with it and comes back only through B's new route.
    let proxy = Socks::start(sshd_b.port);
    b.host = ServerHost::try_from("server.example.com").unwrap();
    b.route = format!("socks5://127.0.0.1:{}", proxy.port)
        .parse::<Exit>()
        .unwrap()
        .public();
    kept.save(&b).unwrap();
    remote.disconnect(&b.id).unwrap();
    assert!(said(&remote, &a, "closed").is_err(), "A was closed with B");
    let b_before = sshd_b.connections();
    remote.connect(&a, &secrets).unwrap();
    assert_eq!(said(&remote, &a, "again").unwrap(), "again");
    let through = proxy.upstream.load(Ordering::SeqCst);
    assert!(through >= 1, "B was reached through its new route");
    assert_eq!(
        sshd_b.connections() - b_before,
        through,
        "every new connection to B came through the proxy"
    );
    assert_eq!(sshd_a.connections(), 2, "A reopened once");

    // 3. B's route is gone: A fails at the route, and nothing reaches B (or A)
    // from this computer directly.
    proxy.kill();
    remote.disconnect(&b.id).unwrap();
    let (b_dark, a_dark) = (sshd_b.connections(), sshd_a.connections());
    let failed = remote.connect(&a, &secrets).unwrap_err();
    assert_eq!(hop(&failed), ServerHop::Route, "{failed}");
    assert_eq!(sshd_b.connections(), b_dark, "nothing reached B directly");
    assert_eq!(sshd_a.connections(), a_dark, "nothing reached A directly");
    let _ = remote.disconnect(&a.id);
    let _ = remote.disconnect(&b.id);
}
