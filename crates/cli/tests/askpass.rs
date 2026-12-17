//! ssh's askpass for a one-time password login is the `anclav` binary itself
//! (ADR 0019). Run as ssh runs it — one argument, the prompt, with
//! `ANCLAV_ASKPASS` naming the app's socket — it prints the app's one answer;
//! it never answers a yes/no question; `anclav proxy <socket>` with the same
//! variable (ssh's `ProxyCommand` inherits it) is the relay, never askpass.
//! Against the test sshd: a password login through a SOCKS5 route with the
//! real binary as both the askpass and the relay.
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

use std::io::Write;
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const ANCLAV: &str = env!("CARGO_BIN_EXE_anclav");
const PASSWORD: &str = "correct horse";

/// The app's side: answers the first connection with the password; counts
/// the connections made within `wait`.
fn answer_once(socket: &Path, wait: Duration) -> JoinHandle<usize> {
    let listener = UnixListener::bind(socket).unwrap();
    listener.set_nonblocking(true).unwrap();
    std::thread::spawn(move || {
        let until = Instant::now() + wait;
        let mut seen = 0;
        while Instant::now() < until {
            if let Ok((mut asker, _)) = listener.accept() {
                if seen == 0 {
                    asker.set_nonblocking(false).unwrap();
                    asker.write_all(format!("{PASSWORD}\n").as_bytes()).unwrap();
                }
                seen += 1;
            } else {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        seen
    })
}

fn anclav(socket: &Path, args: &[&str]) -> Output {
    Command::new(ANCLAV)
        .args(args)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("ANCLAV_ASKPASS", socket)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn socket_dir() -> tempfile::TempDir {
    tempfile::Builder::new().tempdir_in("/tmp").unwrap()
}

#[test]
fn as_sshs_askpass_it_prints_the_apps_one_answer() {
    let dir = socket_dir();
    let socket = dir.path().join("s.ask");
    let served = answer_once(&socket, Duration::from_secs(2));
    let out = anclav(&socket, &["root@203.0.113.5's password: "]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.stdout, format!("{PASSWORD}\n").as_bytes());
    assert_eq!(served.join().unwrap(), 1);
}

#[test]
fn a_question_is_never_answered() {
    let dir = socket_dir();
    let socket = dir.path().join("s.ask");
    let served = answer_once(&socket, Duration::from_secs(1));
    let out = anclav(
        &socket,
        &["Are you sure you want to continue connecting (yes/no/[fingerprint])? "],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(served.join().unwrap(), 0, "the socket was not even asked");
}

#[test]
fn the_route_relay_is_never_taken_for_askpass() {
    let dir = socket_dir();
    let socket = dir.path().join("s.ask");
    let served = answer_once(&socket, Duration::from_secs(1));
    let route = dir.path().join("no-such.route");
    let out = anclav(&socket, &["proxy", route.to_str().unwrap()]);
    assert_ne!(out.status.code(), Some(0), "nothing to relay to");
    assert!(
        !String::from_utf8_lossy(&out.stdout).contains(PASSWORD),
        "the relay never prints the password"
    );
    assert_eq!(
        served.join().unwrap(),
        0,
        "the relay never reads the app's socket"
    );
}

#[cfg(target_os = "macos")]
#[path = "../../remote/tests/support/mod.rs"]
mod support;

/// The real binary as ssh's askpass, behind a wrapper that only notes its
/// exit code and how long its answer was (never the answer), in `log`.
#[cfg(target_os = "macos")]
fn noting_askpass(dir: &Path, log: &Path) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join("askpass");
    std::fs::write(
        &path,
        format!(
            "#!/bin/sh\nout=$('{ANCLAV}' \"$@\"); code=$?\n\
             printf '%s %s\\n' \"$code\" \"${{#out}}\" >> '{}'\n\
             printf '%s\\n' \"$out\"\nexit $code\n",
            log.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[cfg(target_os = "macos")]
#[test]
fn a_password_login_through_a_route_goes_by_the_real_binary_once() {
    use std::num::NonZeroU16;
    use std::sync::atomic::Ordering;

    use anclav_app::{OnceLogin, RemoteHost, Unreached};
    use anclav_domain::{
        Exit, PasswordMethod, Server, ServerHost, ServerId, ServerKey, ServerName, ServerSecrets, ServerUser,
        add_login_key_script,
    };
    use anclav_remote::SshRemote;

    if !Path::new(support::SSHD).exists() {
        eprintln!("no sshd here: skipped");
        return;
    }
    let dir = socket_dir();
    let home = dir.path().join("home");
    std::fs::create_dir_all(home.join(".ssh")).unwrap();
    let data = dir.path().join("data");
    let known = data.join("servers/00000000000000d1.known_hosts");
    let log = dir.path().join("askpass.log");
    let remote = SshRemote::new(
        std::path::PathBuf::from(ANCLAV),
        dir.path().join("r"),
        home,
        move |id| data.join("servers").join(format!("{id}.known_hosts")),
    )
    .with_askpass(noting_askpass(dir.path(), &log));
    let key = remote.new_key().unwrap();
    let sshd = support::Sshd::start_with_home(dir.path(), key.public.as_str(), true);
    let proxy = support::Socks::start(sshd.port);

    let mut server = Server::new(
        ServerId::try_from("00000000000000d1").unwrap(),
        ServerName::try_from("test").unwrap(),
        ServerHost::try_from("server.example.com").unwrap(),
        NonZeroU16::new(sshd.port).unwrap(),
        ServerUser::try_from(support::user()).unwrap(),
        ServerKey::Keychain(key.public.clone()),
    );
    server.route = format!("socks5://127.0.0.1:{}", proxy.port)
        .parse::<Exit>()
        .unwrap()
        .public();
    let host_key = std::fs::read_to_string(dir.path().join("host_ed25519.pub")).unwrap();
    let host_key: Vec<&str> = host_key.split_whitespace().take(2).collect();
    std::fs::create_dir_all(known.parent().unwrap()).unwrap();
    std::fs::write(
        &known,
        format!("[server.example.com]:{} {}\n", sshd.port, host_key.join(" ")),
    )
    .unwrap();
    server.host_key_confirmed = Some(remote.host_key(&server.id).unwrap().unwrap().fingerprint);

    let secrets = ServerSecrets {
        key: Some(key.private),
        ..ServerSecrets::default()
    };
    let login = OnceLogin::Password {
        password: PASSWORD,
        method: PasswordMethod::Password,
    };
    let command = format!("sh -c '{}'", add_login_key_script());
    let line = format!("{}\n", key.public.as_str());
    let e = remote
        .login_once(
            &server,
            &secrets,
            login,
            &command,
            line.as_bytes(),
            Duration::from_secs(60),
        )
        .unwrap_err();
    // An sshd not run as root takes no password: the one sent is refused.
    assert!(e.downcast_ref::<Unreached>().is_some(), "{e}");
    assert_eq!(
        std::fs::read_to_string(&log).unwrap(),
        format!("0 {}\n", PASSWORD.len()),
        "ssh ran anclav as its askpass once, and it answered with the app's password"
    );
    assert_eq!(
        sshd.log().matches("Failed password for").count(),
        1,
        "{}",
        sshd.log()
    );
    assert_eq!(
        proxy.upstream.load(Ordering::SeqCst),
        1,
        "through the route, by `anclav proxy`"
    );
}
