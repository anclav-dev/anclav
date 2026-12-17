//! A server that does not take the app's key yet, against a real sshd (the
//! system's, as this user, in a temp folder): one login with the key the person
//! picked adds the app's key, appending to `authorized_keys`, and the app's key
//! gets in after; a password goes to ssh through the askpass socket only, once;
//! nothing goes to a host key the person did not confirm; the route holds for
//! that login too. Skipped where there is no sshd.

#![cfg(target_os = "macos")]
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

mod support;

use std::num::NonZeroU16;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::Ordering;
use std::time::Duration;

use anclav_app::{OnceLogin, RemoteHost, Unreached};
use anclav_domain::{
    Exit, KeyName, PasswordMethod, PublicExit, PublicKey, Server, ServerHop, ServerHost, ServerId, ServerKey,
    ServerName, ServerSecrets, ServerUser, SshRefusal, add_login_key_script,
};
use anclav_remote::SshRemote;
use support::{Socks, Sshd, pipe, user};

const LIMIT: Duration = Duration::from_secs(60);

struct World {
    dir: tempfile::TempDir,
    remote: SshRemote,
    sshd: Sshd,
    secrets: ServerSecrets,
    app_key: PublicKey,
}

/// `ssh-keygen` makes a key pair at `path`; its public line.
fn key_pair(path: &Path) -> String {
    let made = Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-C", "", "-f"])
        .arg(path)
        .status()
        .unwrap();
    assert!(made.success());
    let public = std::fs::read_to_string(path.with_extension("pub")).unwrap();
    public.split_whitespace().take(2).collect::<Vec<_>>().join(" ")
}

/// ssh's askpass as the app's `anclav` is, with the system's `nc`: it reads
/// the answer from the app's socket and never its own input.
fn askpass(dir: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join("askpass");
    std::fs::write(
        &path,
        "#!/bin/sh\ncase \"$1\" in *yes/no*|*assphrase*) exit 1 ;; esac\n\
         exec /usr/bin/nc -U \"$ANCLAV_ASKPASS\" </dev/null\n",
    )
    .unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// A server that takes only the person's own key (in their `~/.ssh`), not yet
/// the app's.
fn world(passwords: bool) -> Option<World> {
    if !Path::new(support::SSHD).exists() {
        eprintln!("no sshd here: skipped");
        return None;
    }
    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(home.join(".ssh")).unwrap();
    let own = key_pair(&home.join(".ssh/id_ed25519"));
    let data = dir.path().join("data");
    let remote = SshRemote::new(pipe(dir.path()), dir.path().join("r"), home, move |id| {
        data.join("servers").join(format!("{id}.known_hosts"))
    })
    .with_askpass(askpass(dir.path()));
    let key = remote.new_key().unwrap();
    let sshd = Sshd::start_with_home(dir.path(), &own, passwords);
    Some(World {
        dir,
        remote,
        sshd,
        secrets: ServerSecrets {
            key: Some(key.private),
            ..ServerSecrets::default()
        },
        app_key: key.public,
    })
}

fn server(w: &World, seed: &str, route: PublicExit) -> Server {
    let host = if matches!(route, PublicExit::System) {
        "127.0.0.1"
    } else {
        "server.example.com"
    };
    let mut s = Server::new(
        ServerId::try_from(seed).unwrap(),
        ServerName::try_from("test").unwrap(),
        ServerHost::try_from(host).unwrap(),
        NonZeroU16::new(w.sshd.port).unwrap(),
        ServerUser::try_from(user()).unwrap(),
        ServerKey::Keychain(w.app_key.clone()),
    );
    s.route = route;
    s
}

/// Pins `host_key` (`<type> <base64>`) for `s` as the app's first contact
/// would, and the person confirms it: the server as it then is.
fn pin(w: &World, s: &Server, host_key: &str) -> Server {
    let known = w.dir.path().join(format!("data/servers/{}.known_hosts", s.id));
    std::fs::create_dir_all(known.parent().unwrap()).unwrap();
    std::fs::write(&known, format!("[{}]:{} {host_key}\n", s.host, w.sshd.port)).unwrap();
    let mut s = s.clone();
    s.host_key_confirmed = Some(w.remote.host_key(&s.id).unwrap().unwrap().fingerprint);
    s
}

/// The test sshd's own host key, pinned and confirmed for `s`.
fn confirmed(w: &World, s: &Server) -> Server {
    let public = std::fs::read_to_string(w.dir.path().join("host_ed25519.pub")).unwrap();
    let line = public.split_whitespace().take(2).collect::<Vec<_>>().join(" ");
    pin(w, s, &line)
}

fn own() -> KeyName {
    KeyName::try_from("id_ed25519").unwrap()
}

fn password(password: &str) -> OnceLogin<'_> {
    OnceLogin::Password {
        password,
        method: PasswordMethod::Password,
    }
}

fn add_key(w: &World, s: &Server, login: OnceLogin<'_>) -> Result<anclav_app::Ran, anclav_app::AdapterError> {
    let command = format!("sh -c '{}'", add_login_key_script());
    let line = format!("{}\n", w.app_key.as_str());
    w.remote
        .login_once(s, &w.secrets, login, &command, line.as_bytes(), LIMIT)
}

fn refused(e: &anclav_app::AdapterError) -> (ServerHop, Option<SshRefusal>) {
    match e.downcast_ref::<Unreached>() {
        Some(u) => (u.hop, SshRefusal::read(&u.reason)),
        None => panic!("not unreached: {e}"),
    }
}

fn authorized(w: &World) -> String {
    std::fs::read_to_string(w.dir.path().join("srv/.ssh/authorized_keys")).unwrap()
}

#[test]
fn the_persons_own_key_adds_the_app_key_and_the_app_key_gets_in_after() {
    let Some(w) = world(true) else { return };
    let s = server(&w, "00000000000000c1", PublicExit::System);
    let e = w.remote.connect(&s, &w.secrets).unwrap_err();
    assert_eq!(
        refused(&e),
        (ServerHop::Server, Some(SshRefusal::Denied { keys_only: false })),
        "{e}"
    );
    let before = authorized(&w);
    let pinned = w.remote.host_key(&s.id).unwrap().unwrap();
    let mut s = s;
    s.host_key_confirmed = Some(pinned.fingerprint);
    let key = own();

    let ran = add_key(&w, &s, OnceLogin::OwnKey(&key)).unwrap();
    assert_eq!(ran.code, Some(0), "{}", ran.stderr);
    assert_eq!(
        authorized(&w),
        format!("{before}{}\n", w.app_key.as_str()),
        "only appended"
    );
    assert!(
        w.dir.path().join("data/servers").read_dir().unwrap().count() == 1,
        "the host key pinned at the first contact"
    );

    w.remote.connect(&s, &w.secrets).unwrap();
    let ran = w.remote.exec(&s, "echo in", b"", LIMIT).unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout).trim(), "in");
    w.remote.disconnect(&s.id).unwrap();

    // Again: the line is there once.
    assert_eq!(add_key(&w, &s, OnceLogin::OwnKey(&key)).unwrap().code, Some(0));
    assert_eq!(authorized(&w).matches(w.app_key.as_str()).count(), 1);
}

#[test]
fn a_password_reaches_sshd_through_askpass_only_once_and_a_wrong_one_is_named() {
    let Some(w) = world(true) else { return };
    let s = confirmed(&w, &server(&w, "00000000000000c2", PublicExit::System));
    // An sshd not run as root takes no password: every one is wrong here.
    let e = add_key(&w, &s, password("not-the-password")).unwrap_err();
    assert_eq!(
        refused(&e),
        (ServerHop::Server, Some(SshRefusal::Denied { keys_only: false })),
        "{e}"
    );
    assert_eq!(
        w.sshd.log().matches("Failed password for").count(),
        1,
        "ssh sent the password read from the app's socket, once: {}",
        w.sshd.log()
    );
    assert!(
        !w.dir.path().join(format!("r/s-{}.ask", s.id)).exists(),
        "the socket went with the login"
    );
    assert!(!authorized(&w).contains(w.app_key.as_str()));
}

#[test]
fn a_server_that_takes_keys_only_says_so() {
    let Some(w) = world(false) else { return };
    let s = confirmed(&w, &server(&w, "00000000000000c3", PublicExit::System));
    let e = add_key(&w, &s, password("anything")).unwrap_err();
    assert_eq!(
        refused(&e),
        (ServerHop::Server, Some(SshRefusal::Denied { keys_only: true })),
        "{e}"
    );
}

#[test]
fn a_changed_host_key_is_refused_for_the_one_time_login_too() {
    let Some(w) = world(true) else { return };
    let other = key_pair(&w.dir.path().join("other_host"));
    // The person confirmed a key, but the server shows another one now.
    let s = pin(&w, &server(&w, "00000000000000c4", PublicExit::System), &other);
    let e = add_key(&w, &s, OnceLogin::OwnKey(&own())).unwrap_err();
    assert_eq!(
        refused(&e),
        (ServerHop::Server, Some(SshRefusal::HostKeyChanged)),
        "{e}"
    );
    assert!(!authorized(&w).contains(w.app_key.as_str()));
}

#[test]
fn the_one_time_login_goes_through_the_servers_route() {
    let Some(w) = world(true) else { return };
    let proxy = Socks::start(w.sshd.port);
    let route = format!("socks5://127.0.0.1:{}", proxy.port)
        .parse::<Exit>()
        .unwrap()
        .public();
    let s = confirmed(&w, &server(&w, "00000000000000c5", route));
    let ran = add_key(&w, &s, OnceLogin::OwnKey(&own())).unwrap();
    assert_eq!(ran.code, Some(0), "{}", ran.stderr);
    let through = proxy.upstream.load(Ordering::SeqCst);
    assert_eq!(through, 1, "the login went through the proxy");
    assert_eq!(w.sshd.connections(), through, "and never around it");

    proxy.kill();
    let e = add_key(&w, &s, OnceLogin::OwnKey(&own())).unwrap_err();
    assert_eq!(refused(&e).0, ServerHop::Route, "{e}");
    assert_eq!(
        w.sshd.connections(),
        through,
        "nothing reached the server directly"
    );
}

#[test]
fn nothing_goes_to_a_host_key_the_person_did_not_confirm() {
    let Some(w) = world(true) else { return };
    let s = server(&w, "00000000000000c6", PublicExit::System);
    let e = add_key(&w, &s, password("secret")).unwrap_err();
    assert!(e.downcast_ref::<Unreached>().is_none(), "refused before ssh: {e}");
    let mut s = confirmed(&w, &s);
    s.host_key_confirmed = Some("SHA256:anotherkey".into());
    assert!(add_key(&w, &s, OnceLogin::OwnKey(&own())).is_err());
    assert_eq!(w.sshd.connections(), 0, "nothing reached the server");
}
