//! Unit and regression tests for `headless_vault_sock.rs`.

use std::os::unix::fs::PermissionsExt;

use tokio::io::AsyncReadExt;
use tokio::net::UnixStream;

use super::*;

#[tokio::test]
async fn vault_key_server_enforces_modes_serves_key_and_unlinks_on_lock() {
    let dir = tempfile::tempdir().expect("tempdir");
    let key = Zeroizing::new([0x3Cu8; KEY_LEN]);
    let server = VaultKeyServer::start(dir.path(), key).expect("start server");

    let sock_path = anclav_store_fs::vault_key_socket_path(dir.path());
    let run_mode = fs::metadata(sock_path.parent().expect("parent"))
        .expect("run meta")
        .permissions()
        .mode()
        & 0o777;
    let sock_mode = fs::metadata(&sock_path)
        .expect("sock meta")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(run_mode, 0o700);
    assert_eq!(sock_mode, 0o600);

    let mut conn = UnixStream::connect(&sock_path).await.expect("connect");
    let mut got = Vec::new();
    conn.read_to_end(&mut got).await.expect("read key");
    assert_eq!(got, vec![0x3Cu8; KEY_LEN]);

    update_active_key(Zeroizing::new([0x9Fu8; KEY_LEN]));
    let mut conn2 = UnixStream::connect(&sock_path).await.expect("connect 2");
    let mut got2 = Vec::new();
    conn2.read_to_end(&mut got2).await.expect("read updated key");
    assert_eq!(got2, vec![0x9Fu8; KEY_LEN]);

    server.lock_and_zeroize();
    assert!(!sock_path.exists(), "vault-key.sock must be unlinked on lock");
}

#[tokio::test]
async fn drop_does_not_unlink_newer_daemon_socket_and_rejects_symlinks() {
    let dir = tempfile::tempdir().expect("tempdir");
    let sock_path = anclav_store_fs::vault_key_socket_path(dir.path());

    let old_server =
        VaultKeyServer::start(dir.path(), Zeroizing::new([0x11u8; KEY_LEN])).expect("old");
    let new_server =
        VaultKeyServer::start(dir.path(), Zeroizing::new([0x22u8; KEY_LEN])).expect("new");

    drop(old_server);
    assert!(sock_path.exists(), "newer socket must survive old drop");
    assert!(probe_live_socket(&sock_path).await, "newer socket must remain live");

    let mut conn = UnixStream::connect(&sock_path).await.expect("connect new");
    let mut got = Vec::new();
    conn.read_to_end(&mut got).await.expect("read new key");
    assert_eq!(got, vec![0x22u8; KEY_LEN]);

    drop(new_server);
    assert!(!sock_path.exists(), "newer socket unlinked on its own drop");

    let sym_home = tempfile::tempdir().expect("sym home");
    let real_dir = sym_home.path().join("real");
    fs::create_dir(&real_dir).expect("mkdir");
    std::os::unix::fs::symlink(&real_dir, sym_home.path().join("run")).expect("symlink");
    let err = VaultKeyServer::start(sym_home.path(), Zeroizing::new([0x33u8; KEY_LEN]))
        .expect_err("must reject symlinked run dir");
    assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
}

#[tokio::test]
async fn panic_lock_marker_revokes_live_ephemeral_server_and_blocks_restart_until_unlock() {
    let dir = tempfile::tempdir().expect("tempdir");
    let eph = VaultKeyServer::start_ephemeral(dir.path(), Zeroizing::new([0xBBu8; KEY_LEN]))
        .expect("ephemeral");
    let eph_path = eph.socket_path().to_path_buf();

    // Writing vault.locked revokes the live ephemeral server on next connect.
    write_vault_locked_marker(dir.path()).expect("write marker");
    let marker = vault_locked_marker_path(dir.path());
    assert_eq!(
        fs::metadata(&marker).expect("meta").permissions().mode() & 0o777,
        0o600
    );

    let mut conn = UnixStream::connect(&eph_path).await.expect("connect");
    let mut got = Vec::new();
    conn.read_to_end(&mut got).await.expect("read eof");
    assert!(got.is_empty(), "revoked server must never serve key bytes");
    assert!(!eph_path.exists(), "revoked server must unlink its socket");
    drop(eph);

    // New ephemeral servers refuse to start while locked.
    let err = VaultKeyServer::start_ephemeral(dir.path(), Zeroizing::new([0xCCu8; KEY_LEN]))
        .expect_err("must refuse while locked");
    assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);

    // Starting the desktop VaultKeyServer clears vault.locked (unlocks).
    let canon = VaultKeyServer::start(dir.path(), Zeroizing::new([0xAAu8; KEY_LEN]))
        .expect("desktop start unlocks");
    assert!(!marker.exists(), "desktop start must clear vault.locked");
    let eph2 = VaultKeyServer::start_ephemeral(dir.path(), Zeroizing::new([0xDDu8; KEY_LEN]))
        .expect("ephemeral succeeds after unlock");
    assert_ne!(canon.socket_path(), eph2.socket_path());
}

#[tokio::test]
async fn stale_cli_socket_sweep_removes_dead_pids_only_and_skips_symlinks() {
    let dir = tempfile::tempdir().expect("tempdir");
    let run_dir = dir.path().join("run");
    let fake_proc = dir.path().join("proc");
    fs::create_dir_all(&run_dir).expect("run");
    fs::create_dir_all(fake_proc.join("22222")).expect("live proc");

    let dead_sock = run_dir.join("vault-key-cli-11111.sock");
    let live_sock = run_dir.join("vault-key-cli-22222.sock");
    let sym_sock = run_dir.join("vault-key-cli-33333.sock");
    let dead_listener = UnixListener::bind(&dead_sock).expect("bind dead");
    let live_listener = UnixListener::bind(&live_sock).expect("bind live");
    std::os::unix::fs::symlink(&live_sock, &sym_sock).expect("symlink");
    drop(dead_listener);

    ops::sweep_stale_cli_sockets_with_proc(&run_dir, anclav_store_fs::current_uid(), &fake_proc);
    assert!(!dead_sock.exists(), "dead PID cli socket must be swept");
    assert!(live_sock.exists(), "live PID cli socket must be preserved");
    assert!(fs::symlink_metadata(&sym_sock).is_ok(), "symlink must never be unlinked");
    drop(live_listener);
}
