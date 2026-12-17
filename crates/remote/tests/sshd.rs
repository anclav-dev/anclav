//! The ssh adapter against a real sshd: the system's, as this user, in a temp
//! folder (macOS has it at /usr/sbin/sshd), so a "server" that is not Linux and
//! has no KVM; and a SOCKS5 route in front of it. Skipped where there is no sshd.

#![cfg(target_os = "macos")]
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

mod support;

use std::num::NonZeroU16;
use std::time::{Duration, Instant};

use anclav_app::{RemoteHost, Unreached};
use anclav_domain::{
    Exit, PartVersion, Prepared, PublicExit, RemoteFolder, Server, ServerFacts, ServerHop, ServerHost,
    ServerId, ServerKey, ServerName, ServerProblem, ServerSecrets, ServerUser, Sha256Hex, WireGuard,
    part_scripts, probe, tarball_path,
};
use anclav_net::test_peer::TestPeer;
use anclav_remote::{SshRemote, TooSlow};
use support::{Socks, Sshd, free_port, pipe, user};

/// What a command here may take: far more than any of them needs.
const LIMIT: Duration = Duration::from_secs(60);

struct World {
    dir: tempfile::TempDir,
    remote: SshRemote,
    sshd: Sshd,
    secrets: ServerSecrets,
    public: anclav_domain::PublicKey,
}

fn world() -> Option<World> {
    if !std::path::Path::new(support::SSHD).exists() {
        eprintln!("no sshd here: skipped");
        return None;
    }
    // A short folder: socket paths must stay under 104 bytes.
    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let data = dir.path().join("data");
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let remote = SshRemote::new(pipe(dir.path()), dir.path().join("r"), home, move |id| {
        data.join("servers").join(format!("{id}.known_hosts"))
    });
    let key = remote.new_key().unwrap();
    let sshd = Sshd::start(dir.path(), key.public.as_str());
    Some(World {
        dir,
        remote,
        sshd,
        secrets: ServerSecrets {
            key: Some(key.private),
            ..ServerSecrets::default()
        },
        public: key.public,
    })
}

/// Reached directly at 127.0.0.1; through a route by a name only the test proxy
/// knows (a proxy is never asked for this computer's own loopback).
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
        ServerKey::Keychain(w.public.clone()),
    );
    s.route = route;
    s
}

fn socks(port: u16) -> PublicExit {
    format!("socks5://127.0.0.1:{port}")
        .parse::<Exit>()
        .unwrap()
        .public()
}

fn hop(e: &anclav_app::AdapterError) -> ServerHop {
    match e.downcast_ref::<Unreached>() {
        Some(u) => u.hop,
        None => panic!("not unreached: {e}"),
    }
}

#[test]
fn a_key_from_memory_logs_in_and_a_server_without_kvm_says_so() {
    let Some(w) = world() else { return };
    let s = server(&w, "00000000000000a1", PublicExit::System);
    assert!(
        w.remote.host_key(&s.id).unwrap().is_none(),
        "not pinned before connect"
    );
    w.remote.connect(&s, &w.secrets).unwrap();
    let pinned = w
        .remote
        .host_key(&s.id)
        .unwrap()
        .expect("pinned at first connect");
    assert!(pinned.fingerprint.starts_with("SHA256:"), "{pinned:?}");
    let ran = w.remote.exec(&s, "sh -s", probe(None).as_bytes(), LIMIT).unwrap();
    assert_eq!(ran.code, Some(0), "{}", ran.stderr);
    let facts = ServerFacts::parse(&String::from_utf8_lossy(&ran.stdout));
    let problems = facts.problems();
    assert!(problems.contains(&ServerProblem::NoKvm), "{problems:?}");
    assert!(problems.contains(&ServerProblem::NotLinux), "{problems:?}");
    let utc = w.remote.exec(&s, "sh -c 'echo $TZ'", b"", LIMIT).unwrap();
    assert_eq!(
        String::from_utf8_lossy(&utc.stdout).trim(),
        "UTC",
        "a neutral environment"
    );
    w.remote.disconnect(&s.id).unwrap();
}

#[test]
fn a_connection_comes_back_after_the_temporary_folders_cleaner_took_the_keys_files() {
    let Some(w) = world() else { return };
    let s = server(&w, "00000000000000a2", PublicExit::System);
    w.remote.connect(&s, &w.secrets).unwrap();
    assert_eq!(w.remote.exec(&s, "true", b"", LIMIT).unwrap().code, Some(0));
    // Weeks later: the cleaner removed the public key and the agent's socket,
    // then the connection dropped (sleep, a network change).
    let run = w.dir.path().join("r");
    for gone in [format!("s-{}.pub", s.id), format!("s-{}.agent", s.id)] {
        std::fs::remove_file(run.join(gone)).unwrap();
    }
    let exited = w.remote.call(&s, &["-O", "exit"]).command().output().unwrap();
    assert!(exited.status.success());
    let ran = w.remote.exec(&s, "echo back", b"", LIMIT).unwrap();
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout).trim(),
        "back",
        "{}",
        ran.stderr
    );
    assert!(run.join(format!("s-{}.pub", s.id)).exists());
    w.remote.disconnect(&s.id).unwrap();
}

#[test]
fn a_command_that_hangs_on_the_server_is_stopped_at_its_limit_and_the_next_one_runs() {
    let Some(w) = world() else { return };
    let s = server(&w, "00000000000000a2", PublicExit::System);
    w.remote.connect(&s, &w.secrets).unwrap();
    let t = Instant::now();
    let limit = Duration::from_secs(2);
    let e = w.remote.exec(&s, "sleep 120", b"", limit).unwrap_err();
    // macOS has no `timeout`: this computer stops waiting, and says only that.
    let slow = e
        .downcast_ref::<TooSlow>()
        .copied()
        .map(|s| (s.limit, s.on_server));
    assert_eq!(slow, Some((limit, false)), "{e}");
    assert!(t.elapsed() < Duration::from_secs(20), "{:?}", t.elapsed());
    let ran = w.remote.exec(&s, "echo after", b"", LIMIT).unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout).trim(), "after");
    w.remote.disconnect(&s.id).unwrap();
}

#[test]
fn a_routed_server_is_reached_only_through_the_proxy_and_never_directly_after_it_drops() {
    let Some(w) = world() else { return };
    let proxy = Socks::start(w.sshd.port);
    let s = server(&w, "00000000000000b2", socks(proxy.port));
    w.remote.connect(&s, &w.secrets).unwrap();
    let ran = w.remote.exec(&s, "echo through", b"", LIMIT).unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout).trim(), "through");
    let through = proxy.upstream.load(std::sync::atomic::Ordering::SeqCst);
    assert!(through >= 1);
    assert_eq!(
        w.sshd.connections(),
        through,
        "every connection came through the proxy"
    );

    // Socket forwarding works over the route and comes back over the same route after a drop.
    let remote_sock = w.dir.path().join("echo.sock");
    let local_sock = w.dir.path().join("fwd.sock");
    let listener = std::os::unix::net::UnixListener::bind(&remote_sock).unwrap();
    std::thread::spawn(move || {
        use std::io::{Read, Write};
        for mut c in listener.incoming().flatten() {
            let mut b = [0u8; 4];
            if c.read_exact(&mut b).is_ok() {
                let _ = c.write_all(&b);
            }
        }
    });
    w.remote
        .forward(&s, &local_sock, remote_sock.to_str().unwrap())
        .unwrap();
    let ping = |sock: &std::path::Path| {
        use std::io::{Read, Write};
        let mut c = std::os::unix::net::UnixStream::connect(sock).unwrap();
        c.write_all(b"ping").unwrap();
        let mut out = [0u8; 4];
        c.read_exact(&mut out).unwrap();
        out
    };
    assert_eq!(&ping(&local_sock), b"ping");
    let exited = w.remote.call(&s, &["-O", "exit"]).command().output().unwrap();
    assert!(exited.status.success());
    let ran = w.remote.exec(&s, "echo back", b"", LIMIT).unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout).trim(), "back");
    assert_eq!(
        &ping(&local_sock),
        b"ping",
        "forward set again on the routed reconnect"
    );
    let through = proxy.upstream.load(std::sync::atomic::Ordering::SeqCst);
    assert_eq!(
        w.sshd.connections(),
        through,
        "reconnect stayed through the proxy"
    );

    proxy.kill();
    let failed = w.remote.exec(&s, "echo again", b"", LIMIT).unwrap_err();
    assert_eq!(hop(&failed), ServerHop::Route, "{failed}");
    assert_eq!(
        w.sshd.connections(),
        through,
        "nothing reached the server directly"
    );
    w.remote.disconnect(&s.id).unwrap();
}

#[test]
fn a_route_that_refuses_fails_closed() {
    let Some(w) = world() else { return };
    let s = server(&w, "00000000000000c3", socks(free_port()));
    let refused = w.remote.connect(&s, &w.secrets).unwrap_err();
    assert_eq!(hop(&refused), ServerHop::Route, "{refused}");
    assert_eq!(w.sshd.connections(), 0, "no direct attempt");
}

#[test]
fn a_wireguard_routed_server_uses_in_tunnel_dns_and_fails_closed_when_dark() {
    let Some(w) = world() else { return };
    let peer = TestPeer::start_forwarding(w.sshd.port, w.sshd.port);
    let wg = Exit::WireGuard(Box::new(WireGuard::from_conf(&peer.conf()).unwrap()));
    let (route, route_secrets) = wg.split();
    let s = server(&w, "00000000000000e5", route);
    let secrets = ServerSecrets {
        key: w.secrets.key.clone(),
        route: route_secrets,
    };

    // 1. SSH connects through the real WireGuard TestPeer using in-tunnel DNS
    // ("server.example.com" is never resolved via host DNS).
    w.remote.connect(&s, &secrets).unwrap();
    let ran = w.remote.exec(&s, "echo through-wg", b"", LIMIT).unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout).trim(), "through-wg");
    let seen = peer.seen();
    assert!(
        seen.contains(&"dns server.example.com".to_owned()),
        "in-tunnel DNS must resolve server hostname: {seen:?}"
    );
    assert!(
        seen.contains(&format!("tcp {}", w.sshd.port)),
        "TCP must traverse the WireGuard tunnel: {seen:?}"
    );
    let after_first = w.sshd.connections();
    assert!(after_first >= 1);

    // 2. Reconnecting after ControlMaster exits reuses the shared WgClient inside Relay.
    let exited = w.remote.call(&s, &["-O", "exit"]).command().output().unwrap();
    assert!(exited.status.success());
    let ran = w.remote.exec(&s, "echo again-wg", b"", LIMIT).unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout).trim(), "again-wg");
    let after_reconnect = w.sshd.connections();
    assert!(after_reconnect > after_first);

    // 3. Post-handshake dark tunnel on a LIVE Relay/WgClient (without disconnect):
    // fails closed with ServerHop::Route and NEVER connects directly to sshd.
    let exited = w.remote.call(&s, &["-O", "exit"]).command().output().unwrap();
    assert!(exited.status.success());
    peer.go_dark(true);
    let live_failed = w.remote.exec(&s, "echo while-dark", b"", LIMIT).unwrap_err();
    assert_eq!(hop(&live_failed), ServerHop::Route, "{live_failed}");
    assert!(
        !live_failed.to_string().to_ascii_lowercase().contains("proxy"),
        "{live_failed}"
    );
    assert_eq!(
        w.sshd.connections(),
        after_reconnect,
        "no direct connection when live WireGuard tunnel goes dark"
    );

    // 4. Cold-start dark tunnel after disconnect also fails closed with ServerHop::Route.
    w.remote.disconnect(&s.id).unwrap();
    let cold_failed = w.remote.connect(&s, &secrets).unwrap_err();
    assert_eq!(hop(&cold_failed), ServerHop::Route, "{cold_failed}");
    assert_eq!(
        w.sshd.connections(),
        after_reconnect,
        "no direct connection on cold dark WireGuard tunnel"
    );
    w.remote.disconnect(&s.id).unwrap();
}

/// A remote part whose helper only writes down how it was run.
fn test_part(dir: &std::path::Path, version: &str) -> (std::path::PathBuf, Sha256Hex) {
    let stage = dir.join("stage");
    std::fs::create_dir_all(&stage).unwrap();
    std::fs::write(stage.join("VERSION"), format!("{version}\n")).unwrap();
    let helper = stage.join("anclav-remote");
    std::fs::write(&helper, "#!/bin/sh\necho \"$*\" > \"$(dirname \"$0\")/ran\"\n").unwrap();
    std::process::Command::new("chmod")
        .arg("755")
        .arg(&helper)
        .status()
        .unwrap();
    let tarball = dir.join("part.tar.gz");
    let made = std::process::Command::new("tar")
        .arg("-czf")
        .arg(&tarball)
        .arg("-C")
        .arg(&stage)
        .args(["VERSION", "anclav-remote"])
        .status()
        .unwrap();
    assert!(made.success());
    let sum = std::process::Command::new("shasum")
        .args(["-a", "256"])
        .arg(&tarball)
        .output()
        .unwrap();
    let sum = String::from_utf8_lossy(&sum.stdout)
        .split_whitespace()
        .next()
        .unwrap()
        .to_owned();
    (tarball, Sha256Hex::try_from(sum).unwrap())
}

#[test]
fn the_remote_part_goes_up_checked_unpacks_and_is_not_sent_twice() {
    let Some(w) = world() else { return };
    let mut s = server(&w, "00000000000000d4", PublicExit::System);
    let place = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let folder = format!("{}/data", place.path().display());
    s.folder = Some(RemoteFolder::try_from(folder.as_str()).unwrap());
    let version = PartVersion::try_from("0.1.0+test").unwrap();
    let (tarball, sha) = test_part(place.path(), version.as_str());
    w.remote.connect(&s, &w.secrets).unwrap();
    let sh = |script: String| {
        let ran = w.remote.exec(&s, "sh -s", script.as_bytes(), LIMIT).unwrap();
        assert_eq!(ran.code, Some(0), "{}", ran.stderr);
        String::from_utf8_lossy(&ran.stdout).into_owned()
    };

    let prepared = Prepared::parse(&sh(part_scripts::prepare(s.folder.as_ref(), &version))).unwrap();
    assert!(prepared.folder.as_str().ends_with("/data"), "{prepared:?}");
    assert_eq!(prepared.unpacked, None);
    let to = tarball_path(&prepared.folder, &version);
    let wrong = "0".repeat(64);
    assert!(w.remote.upload(&s, &tarball, &to, &wrong, &mut |_| {}).is_err());
    assert!(
        !std::path::Path::new(&to).exists(),
        "a copy that differs is removed"
    );

    let mut sent = 0;
    w.remote
        .upload(&s, &tarball, &to, sha.as_str(), &mut |n| sent = n)
        .unwrap();
    assert_eq!(sent, std::fs::metadata(&tarball).unwrap().len());
    sh(part_scripts::unpack(&prepared.folder, &version, &sha));
    assert!(
        !std::path::Path::new(&to).exists(),
        "the tarball goes once unpacked"
    );
    sh(part_scripts::install(&prepared.folder, &version));
    let ran =
        std::fs::read_to_string(format!("{}/versions/0.1.0+test/ran", prepared.folder.as_str())).unwrap();
    assert_eq!(ran.trim(), format!("install --data {}", prepared.folder.as_str()));

    let again = Prepared::parse(&sh(part_scripts::prepare(s.folder.as_ref(), &version))).unwrap();
    assert_eq!(
        again.unpacked,
        Some(sha),
        "an unpacked version is known by its sha256"
    );
    let checked = ServerFacts::parse(&sh(probe(s.folder.as_ref())));
    assert_eq!(checked.part, None, "no current link until the helper makes one");
    w.remote.disconnect(&s.id).unwrap();
}
