//! A machine's SSH exit through its exit link, end to end against a real sshd
//! (the system's, as this user): the same tunnel the VMM runs (`anclav-net`'s
//! `SshTunnel`, its `ssh` reaching the server only by `ProxyCommand` into the
//! link's socket) and the link the start makes. The server is kept directly,
//! then put behind a SOCKS proxy while the exit runs: the old connection is
//! cut, the new one goes only through the proxy; the proxy dies: nothing goes
//! direct. Skipped where there is no sshd.

#![cfg(target_os = "macos")]
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

mod support;

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::num::NonZeroU16;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anclav_app::{RemoteHost, ServerStore};
use anclav_domain::{
    Exit, ProxyNames, Server, ServerHost, ServerId, ServerKey, ServerName, ServerSecrets, ServerUser, SshExit,
};
use anclav_net::{ProxyPipe, SshTunnel, SshTunnelConfig};
use anclav_remote::{GivenSecrets, SshRemote, serve_link};
use anclav_vmm_protocol::server_link::{EXIT_LINK_SOCKET, LinkRole};
use support::{Kept, Socks, Sshd, pipe, user};
use zeroize::Zeroizing;

/// A link at work in a thread, as its own process would run it.
struct Link {
    alive: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Link {
    fn start(dir: &Path, n: u8, kept: &Kept, given: &GivenSecrets, run: &Path, sid: &ServerId) -> Self {
        let own = anclav_remote::short_run_dir(&dir.join(format!("l{n}"))).unwrap();
        let home = dir.join("home");
        let kh = dir.join("kh");
        let remote = Arc::new(
            SshRemote::new(pipe(dir), own, home, move |id| {
                kh.join(format!("{id}.known_hosts"))
            })
            .with_servers(kept.clone(), given.clone()),
        );
        let alive = Arc::new(AtomicBool::new(true));
        let (kept, given, at, sid, on) = (
            kept.clone(),
            given.clone(),
            run.to_owned(),
            sid.clone(),
            alive.clone(),
        );
        let thread = std::thread::spawn(move || {
            let _ = serve_link(&remote, kept, given, &at, &sid, LinkRole::Exit, &|| {
                on.load(Ordering::SeqCst)
            });
        });
        let socket = run.join(EXIT_LINK_SOCKET);
        let since = Instant::now();
        while !socket.exists() {
            assert!(
                since.elapsed() < Duration::from_secs(10),
                "the link did not listen"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        Self {
            alive,
            thread: Some(thread),
        }
    }

    /// Waits for it to end by itself (the server's way changed).
    fn ended(mut self) {
        let thread = self.thread.take().unwrap();
        let since = Instant::now();
        while !thread.is_finished() {
            assert!(
                since.elapsed() < Duration::from_secs(10),
                "the link went on the old way"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = thread.join();
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A server that sends back what it gets, beside sshd (what the exit reaches).
fn echo() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for mut c in listener.incoming().flatten() {
            std::thread::spawn(move || {
                let mut b = [0u8; 4];
                if c.read_exact(&mut b).is_ok() {
                    let _ = c.write_all(&b);
                }
            });
        }
    });
    port
}

/// One round trip through the exit's SOCKS5 socket to the echo server.
fn through_exit(socks: &Path, port: u16) -> bool {
    let round = || -> std::io::Result<bool> {
        let mut c = UnixStream::connect(socks)?;
        c.set_read_timeout(Some(Duration::from_secs(5)))?;
        c.write_all(&[5, 1, 0])?;
        let mut hello = [0u8; 2];
        c.read_exact(&mut hello)?;
        let p = port.to_be_bytes();
        c.write_all(&[5, 1, 0, 1, 127, 0, 0, 1, p[0], p[1]])?;
        let mut reply = [0u8; 10];
        c.read_exact(&mut reply)?;
        if reply[1] != 0 {
            return Ok(false);
        }
        c.write_all(b"ping")?;
        let mut back = [0u8; 4];
        c.read_exact(&mut back)?;
        Ok(&back == b"ping")
    };
    round().unwrap_or(false)
}

fn eventually(limit: Duration, mut ok: impl FnMut() -> bool) -> bool {
    let since = Instant::now();
    while since.elapsed() < limit {
        if ok() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    false
}

#[test]
fn a_running_ssh_exit_follows_its_servers_way_and_never_goes_direct() {
    if !Path::new(support::SSHD).exists() {
        eprintln!("no sshd here: skipped");
        return;
    }
    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let (at_s, run, work) = (dir.path().join("s"), dir.path().join("m"), dir.path().join("t"));
    for d in [&at_s, &run, &work, &dir.path().join("home")] {
        std::fs::create_dir_all(d).unwrap();
    }
    let keys = SshRemote::new(
        pipe(dir.path()),
        dir.path().join("r0"),
        dir.path().join("home"),
        |_| PathBuf::new(),
    );
    let key = keys.new_key().unwrap();
    let sshd = Sshd::start(&at_s, key.public.as_str());
    let host_key: String = std::fs::read_to_string(at_s.join("host_ed25519.pub"))
        .unwrap()
        .split_whitespace()
        .take(2)
        .collect::<Vec<_>>()
        .join(" ");
    let port = echo();

    // The server, kept directly; the exit names it.
    let sid = ServerId::try_from("00000000000000e1").unwrap();
    let mut server = Server::new(
        sid.clone(),
        ServerName::try_from("exit-box").unwrap(),
        ServerHost::try_from("127.0.0.1").unwrap(),
        NonZeroU16::new(sshd.port).unwrap(),
        ServerUser::try_from(user()).unwrap(),
        ServerKey::Keychain(key.public.clone()),
    );
    let kept = Kept::default();
    kept.save(&server).unwrap();
    let mut given = BTreeMap::new();
    given.insert(sid.as_str().to_owned(), ServerSecrets::default());
    let given = GivenSecrets::new(given);
    let first = Link::start(dir.path(), 1, &kept, &given, &run, &sid);

    let exit = SshExit::new(
        "127.0.0.1",
        sshd.port,
        &user(),
        &host_key,
        ProxyNames::Proxy,
        key.private.0.clone(),
        None,
    )
    .unwrap();
    let cfg = SshTunnelConfig {
        host: exit.host.clone(),
        port: exit.port,
        user: exit.user.clone(),
        known_hosts_line: exit.known_hosts_line(),
        private_key: Zeroizing::new(exit.private_key.clone()),
        passphrase: None,
        route: Some(ProxyPipe {
            program: pipe(dir.path()),
            verb: "proxy".into(),
            socket: run.join(EXIT_LINK_SOCKET),
        }),
    };
    let mut tunnel = SshTunnel::start(&work, &cfg, None).unwrap();
    let socks = tunnel.socket().to_owned();

    // 1. Through the link to the server kept directly.
    assert!(
        eventually(Duration::from_secs(20), || through_exit(&socks, port)),
        "{}",
        sshd.log()
    );
    let direct = sshd.connections();
    assert!(direct >= 1);

    // 2. The server is put behind a SOCKS proxy while the exit runs: the link
    // ends (its connection with it), a new one is made with the new way.
    let proxy = Socks::start(sshd.port);
    server.host = ServerHost::try_from("server.example.com").unwrap();
    server.route = format!("socks5://127.0.0.1:{}", proxy.port)
        .parse::<Exit>()
        .unwrap()
        .public();
    kept.save(&server).unwrap();
    first.ended();
    let second = Link::start(dir.path(), 2, &kept, &given, &run, &sid);
    assert!(
        eventually(Duration::from_secs(40), || through_exit(&socks, port)),
        "{}",
        sshd.log()
    );
    let through = proxy.upstream.load(Ordering::SeqCst);
    assert!(through >= 1, "the exit reached its server through the proxy");
    assert_eq!(
        sshd.connections() - direct,
        through,
        "every new connection to the server came through the proxy"
    );

    // 3. The proxy dies: the exit fails, nothing reaches the server directly.
    proxy.kill();
    let dark = sshd.connections();
    assert!(!eventually(Duration::from_secs(8), || through_exit(&socks, port)));
    assert_eq!(sshd.connections(), dark, "nothing reached the server directly");
    tunnel.stop();
    drop(second);
}

#[test]
fn an_ssh_exit_on_this_computer_is_pinned_by_its_probe_and_carries_traffic() {
    if !Path::new(support::SSHD).exists() {
        eprintln!("no sshd here: skipped");
        return;
    }
    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let (at_s, work) = (dir.path().join("s"), dir.path().join("t"));
    for d in [&at_s, &work] {
        std::fs::create_dir_all(d).unwrap();
    }
    let keys = SshRemote::new(
        pipe(dir.path()),
        dir.path().join("r0"),
        dir.path().join("home"),
        |_| PathBuf::new(),
    );
    let key = keys.new_key().unwrap();
    let sshd = Sshd::start(&at_s, key.public.as_str());
    let port = echo();
    // The person's own `ssh -D`-like endpoint here: its key as the probe reads it.
    let probed = anclav_net::probe_ssh_host_key("127.0.0.1", sshd.port).unwrap();
    let served = std::fs::read_to_string(at_s.join("host_ed25519.pub")).unwrap();
    assert!(served.starts_with(&probed.host_key), "{probed:?}");
    let exit = SshExit::new(
        "localhost",
        sshd.port,
        &user(),
        &probed.host_key,
        ProxyNames::Proxy,
        key.private.0.clone(),
        None,
    )
    .unwrap();
    let cfg = SshTunnelConfig {
        host: exit.host.clone(),
        port: exit.port,
        user: exit.user.clone(),
        known_hosts_line: exit.known_hosts_line(),
        private_key: Zeroizing::new(exit.private_key.clone()),
        passphrase: None,
        route: None,
    };
    let mut tunnel = SshTunnel::start(&work, &cfg, None).unwrap();
    let socks = tunnel.socket().to_owned();
    assert!(
        eventually(Duration::from_secs(20), || through_exit(&socks, port)),
        "{}",
        sshd.log()
    );
    tunnel.stop();
    // Stopped: nothing is carried any more, and nothing goes around it.
    assert!(!through_exit(&socks, port));
}
