//! `anclav server-link`, the real binary, as a machine's start runs it (ADR 0034
//! §4): the secrets on its stdin, the kept servers from the data directory. It
//! listens on the run folder's link socket and reaches the server the way it is
//! kept (here directly, a local server), and ends by itself when that way
//! changes: its socket goes, nothing is carried the old way.
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::num::NonZeroU16;
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anclav_app::ServerStore;
use anclav_domain::{KeyName, Server, ServerHost, ServerId, ServerKey, ServerName, ServerUser};
use anclav_store_fs::{FsServers, Layout};
use anclav_vmm_protocol::server_link::{EXIT_LINK_SOCKET, LinkRole, link_args};

const ANCLAV: &str = env!("CARGO_BIN_EXE_anclav");

fn echo() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for mut c in listener.incoming().flatten() {
            let mut b = [0u8; 4];
            if c.read_exact(&mut b).is_ok() {
                let _ = c.write_all(&b);
            }
        }
    });
    port
}

#[test]
fn a_link_reaches_its_server_as_kept_and_ends_when_the_way_changes() {
    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let (home, run) = (dir.path().join("data"), dir.path().join("m"));
    std::fs::create_dir_all(&run).unwrap();
    let servers = FsServers::new(Layout::new(home.clone()));
    let id = ServerId::try_from("00000000000000f1").unwrap();
    let mut server = Server::new(
        id.clone(),
        ServerName::try_from("here").unwrap(),
        ServerHost::try_from("127.0.0.1").unwrap(),
        NonZeroU16::new(echo()).unwrap(),
        ServerUser::try_from("me").unwrap(),
        ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
    );
    servers.save(&server).unwrap();

    let mut link = Command::new(ANCLAV)
        .args(link_args(&run, id.as_str(), LinkRole::Exit))
        .env("ANCLAV_HOME", &home)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    link.stdin
        .take()
        .unwrap()
        .write_all(format!(r#"{{"{id}":{{}}}}"#).as_bytes())
        .unwrap();
    // As a start does: the run folder names the link it started.
    std::fs::write(run.join(LinkRole::Exit.pid_file()), link.id().to_string()).unwrap();
    let socket = run.join(EXIT_LINK_SOCKET);
    let since = Instant::now();
    while !socket.exists() {
        assert!(
            since.elapsed() < Duration::from_secs(20),
            "the link did not listen"
        );
        assert!(
            link.try_wait().unwrap().is_none(),
            "the link ended before it listened"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut c = UnixStream::connect(&socket).unwrap();
    c.write_all(b"ping").unwrap();
    let mut back = [0u8; 4];
    c.read_exact(&mut back).unwrap();
    assert_eq!(&back, b"ping", "reached the server as kept");

    // The server is put behind a route: this link ends by itself and its
    // connection with it.
    server.route = "socks5://127.0.0.1:9"
        .parse::<anclav_domain::Exit>()
        .unwrap()
        .split()
        .0;
    server.host = ServerHost::try_from("server.example.com").unwrap();
    servers.save(&server).unwrap();
    let since = Instant::now();
    while link.try_wait().unwrap().is_none() {
        assert!(
            since.elapsed() < Duration::from_secs(10),
            "the link went on the old way"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut after = [0u8; 1];
    assert!(
        matches!(c.read(&mut after), Ok(0) | Err(_)),
        "its connection ended"
    );
    assert!(!socket.exists(), "its socket went");
}
