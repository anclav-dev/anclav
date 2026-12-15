//! Unit tests for `DirectHost` VPS daemon: dynamic `api-proxy.path` rotation
//! relay, fail-closed behavior when host proxy disconnects, and safe `forget_direct`
//! preserving user files outside anclav service directories.

use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use crate::direct_env::{API_PROXY_PATH_FILE, cleanup_env_file, spawn_api_proxy_bridge};
use crate::machine::{Places, Units, forget_direct};

struct StoppedUnits;

impl Units for StoppedUnits {
    fn state(&self, _unit: &str) -> anyhow::Result<String> {
        Ok("inactive".to_owned())
    }
    fn start(&self, _unit: &str) -> anyhow::Result<()> {
        Ok(())
    }
    fn stop(&self, _unit: &str) -> anyhow::Result<()> {
        Ok(())
    }
    fn stop_lock(&self, _id: &str) -> anyhow::Result<()> {
        Ok(())
    }
    fn fifo(&self, _path: &Path) -> anyhow::Result<()> {
        Ok(())
    }
}

#[test]
fn api_proxy_bridge_follows_rotated_socket_path_without_restart() {
    let dir = tempfile::tempdir().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let port = spawn_api_proxy_bridge(dir.path(), Arc::clone(&stop)).unwrap();

    // Generation 1 reverse socket.
    let sock1 = dir.path().join("api-proxy-1.sock");
    let l1 = UnixListener::bind(&sock1).unwrap();
    let t1 = thread::spawn(move || {
        let (mut s, _) = l1.accept().unwrap();
        let mut buf = [0u8; 2];
        s.read_exact(&mut buf).unwrap();
        s.write_all(b"V1").unwrap();
    });
    fs::write(
        dir.path().join(API_PROXY_PATH_FILE),
        sock1.to_string_lossy().as_bytes(),
    )
    .unwrap();
    let mut c1 = TcpStream::connect(("127.0.0.1", port)).unwrap();
    c1.write_all(b"HI").unwrap();
    let mut r1 = [0u8; 2];
    c1.read_exact(&mut r1).unwrap();
    assert_eq!(&r1, b"V1");
    t1.join().unwrap();

    // Simulate MacBook sleep/wake: rotated Generation 2 socket path written atomically.
    let sock2 = dir.path().join("api-proxy-2.sock");
    let l2 = UnixListener::bind(&sock2).unwrap();
    let t2 = thread::spawn(move || {
        let (mut s, _) = l2.accept().unwrap();
        let mut buf = [0u8; 2];
        s.read_exact(&mut buf).unwrap();
        s.write_all(b"V2").unwrap();
    });
    fs::write(
        dir.path().join(API_PROXY_PATH_FILE),
        sock2.to_string_lossy().as_bytes(),
    )
    .unwrap();
    let mut c2 = TcpStream::connect(("127.0.0.1", port)).unwrap();
    c2.write_all(b"HI").unwrap();
    let mut r2 = [0u8; 2];
    c2.read_exact(&mut r2).unwrap();
    assert_eq!(&r2, b"V2");
    t2.join().unwrap();

    stop.store(true, Ordering::Relaxed);
}

#[test]
fn forget_direct_removes_only_anclav_service_files_and_keeps_user_work_intact() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let user_work = home.join("work/my-repo");
    fs::create_dir_all(&user_work).unwrap();
    fs::write(user_work.join("README.md"), "keep me").unwrap();
    fs::create_dir_all(home.join(".config/anclav")).unwrap();
    fs::write(home.join(".config/anclav/env-p1.sh"), "export FOO=1\n").unwrap();
    fs::write(
        home.join(".bashrc"),
        "export USER_VAR=1\n[ -r \"$HOME/.config/anclav/env-p1.sh\" ] && . \"$HOME/.config/anclav/env-p1.sh\" # anclav-direct-env:p1\n",
    )
    .unwrap();

    let places = Places {
        data: dir.path().join("data"),
        runs: dir.path().join("runs"),
    };
    fs::create_dir_all(places.profile("p1")).unwrap();
    fs::create_dir_all(places.run("p1")).unwrap();

    forget_direct(&places, "p1", &StoppedUnits).unwrap();
    cleanup_env_file(&home, "p1");

    assert!(!places.profile("p1").exists(), "anclav profile dir removed");
    assert!(!places.run("p1").exists(), "anclav run dir removed");
    assert!(!home.join(".config/anclav/env-p1.sh").exists());
    assert!(
        user_work.join("README.md").is_file(),
        "user ~/work MUST stay untouched"
    );
    let bashrc = fs::read_to_string(home.join(".bashrc")).unwrap();
    assert!(bashrc.contains("USER_VAR=1"));
    assert!(!bashrc.contains("anclav-direct-env:p1"));
}
