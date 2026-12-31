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
            "printf '%s|%s|%s|%s|%s|%s|%s|%s' \"$NEARAI_API_KEY\" \"$OPENROUTER_API_KEY\" \"$ANTHROPIC_API_KEY\" \"$ANTHROPIC_BASE_URL\" \"$OPENAI_API_KEY\" \"$OPENAI_BASE_URL\" \"$CODEX_API_KEY\" \"$PATH\"",
        ])
        .env_clear()
        .env("HOME", &home)
        .env("PATH", "/usr/bin:/bin")
        .env("ANTHROPIC_API_KEY", "sk-local-stale")
        .env("ANTHROPIC_BASE_URL", "http://127.0.0.1:18080/anthropic")
        .env("OPENAI_API_KEY", "sk-local-ollama")
        .env("OPENAI_BASE_URL", "http://127.0.0.1:11434/v1")
        .env("CODEX_API_KEY", "anclav-proxy-legacy")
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
    assert_eq!(parts.len(), 8, "{stdout}");
    assert_eq!(parts[0], "sk-near-e2e-ram");
    assert_eq!(parts[1], "sk-or-e2e");
    assert_eq!(parts[2], "", "stale loopback dummy proxy key must be stripped");
    assert_eq!(parts[3], "", "stale loopback proxy base URL must be stripped");
    assert_eq!(
        parts[4], "sk-local-ollama",
        "user-owned sk-local-* key must never be stripped"
    );
    assert_eq!(
        parts[5], "http://127.0.0.1:11434/v1",
        "non-proxy OPENAI_BASE_URL must not be stripped"
    );
    assert_eq!(parts[6], "", "legacy anclav-proxy-* key must be stripped");
    let expected_bin = format!("{}/.local/bin:", home.display());
    assert!(parts[7].starts_with(&expected_bin), "PATH={}", parts[7]);
}

#[test]
fn direct_exec_uses_direct_session_sock_with_legacy_env_fallback() {
    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let legacy_sock = dir.path().join("legacy.sock");
    let primary_sock = dir.path().join("primary.sock");
    let legacy_listener = UnixListener::bind(&legacy_sock).unwrap();
    let primary_listener = UnixListener::bind(&primary_sock).unwrap();

    let legacy_srv = thread::spawn(move || {
        let (mut stream, _) = legacy_listener.accept().unwrap();
        stream.write_all(b"FROM_SOCK=legacy\n").unwrap();
    });
    let primary_srv = thread::spawn(move || {
        let (mut stream, _) = primary_listener.accept().unwrap();
        stream.write_all(b"FROM_SOCK=primary\n").unwrap();
    });

    // 1. Falls back to legacy ANCLAV_DIRECT_SESSION_SOCK when DIRECT_SESSION_SOCK is unset.
    let legacy_out = Command::new(env!("CARGO_BIN_EXE_anclav-remote"))
        .args([
            "direct-exec",
            "--",
            "/bin/sh",
            "-c",
            "printf '%s|%s' \"$FROM_SOCK\" \"$OPENAI_API_KEY\"",
        ])
        .env_clear()
        .env("HOME", &home)
        .env("PATH", "/usr/bin:/bin")
        .env("ANCLAV_DIRECT_SESSION_SOCK", &legacy_sock)
        .env("OPENAI_API_KEY", "sk-local-ollama")
        .env("OPENAI_BASE_URL", "http://127.0.0.1:11434/v1")
        .output()
        .unwrap();
    legacy_srv.join().unwrap();
    assert!(legacy_out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&legacy_out.stdout),
        "legacy|sk-local-ollama"
    );

    // 2. DIRECT_SESSION_SOCK takes precedence over legacy ANCLAV_DIRECT_SESSION_SOCK.
    let primary_out = Command::new(env!("CARGO_BIN_EXE_anclav-remote"))
        .args(["direct-exec", "--", "/bin/sh", "-c", "printf '%s' \"$FROM_SOCK\""])
        .env_clear()
        .env("HOME", &home)
        .env("PATH", "/usr/bin:/bin")
        .env("DIRECT_SESSION_SOCK", &primary_sock)
        .env("ANCLAV_DIRECT_SESSION_SOCK", &legacy_sock)
        .output()
        .unwrap();
    primary_srv.join().unwrap();
    assert!(primary_out.status.success());
    assert_eq!(String::from_utf8_lossy(&primary_out.stdout), "primary");
}
