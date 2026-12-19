//! End-to-end test for `anclav-remote direct-exec`: verifies RAM-only secret
//! delivery over `session.sock`, `PATH` augmentation, and stale proxy env cleanup.

use std::io::Write;
use std::os::unix::net::UnixListener;
use std::process::Command;
use std::thread;

#[test]
fn direct_exec_injects_session_socket_vars_augments_path_and_strips_stale_proxy_env() {
    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let sock = dir.path().join("session.sock");
    let listener = UnixListener::bind(&sock).unwrap();

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .write_all(b"NEARAI_API_KEY=sk-near-e2e-ram\nOPENROUTER_API_KEY=sk-or-e2e\n")
            .unwrap();
    });

    let out = Command::new(env!("CARGO_BIN_EXE_anclav-remote"))
        .args(["direct-exec", "--socket"])
        .arg(&sock)
        .args([
            "--",
            "/bin/sh",
            "-c",
            "printf '%s|%s|%s|%s' \"$NEARAI_API_KEY\" \"$OPENROUTER_API_KEY\" \"$ANTHROPIC_API_KEY\" \"$PATH\"",
        ])
        .env_clear()
        .env("HOME", &home)
        .env("PATH", "/usr/bin:/bin")
        .env("ANTHROPIC_API_KEY", "anclav-proxy-stale")
        .env("ANTHROPIC_BASE_URL", "http://127.0.0.1:18080/anthropic")
        .output()
        .unwrap();

    server.join().unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let parts: Vec<&str> = stdout.split('|').collect();
    assert_eq!(parts.len(), 4, "{stdout}");
    assert_eq!(parts[0], "sk-near-e2e-ram");
    assert_eq!(parts[1], "sk-or-e2e");
    assert_eq!(parts[2], "", "stale dummy proxy key must be stripped");
    let expected_bin = format!("{}/.local/bin:", home.display());
    assert!(parts[3].starts_with(&expected_bin), "PATH={}", parts[3]);
}
