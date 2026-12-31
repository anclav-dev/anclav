use std::io::{Read, Write};
use std::net::TcpListener;
use std::os::unix::net::UnixStream;
use std::sync::mpsc;
use std::thread;

use anclav_domain::SecretVar;

use super::{ServerCall, UpstreamDialer, VaultProxyHandle};
use crate::command::Call;
use crate::vault_dial::{Upstream, Upstreams};

fn secret_var(name: &str, value: &str) -> SecretVar {
    SecretVar {
        name: name.into(),
        value: anclav_domain::SecretValue::try_from(value.to_owned()).unwrap(),
    }
}

fn send_unix(sock: &std::path::Path, raw: &str) -> String {
    let mut stream = UnixStream::connect(sock).unwrap();
    stream.write_all(raw.as_bytes()).unwrap();
    let mut out = String::new();
    stream.read_to_string(&mut out).unwrap();
    out
}

fn loopback_upstreams(port: u16) -> Upstreams {
    let up = Upstream {
        host: "127.0.0.1".into(),
        port,
        tls: false,
    };
    Upstreams {
        anthropic: up.clone(),
        openai: up,
    }
}

fn mock_upstream() -> (u16, mpsc::Receiver<String>) {
    mock_upstream_n(1)
}

fn mock_upstream_n(count: usize) -> (u16, mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for _ in 0..count {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut req = Vec::new();
            let mut buf = [0u8; 4096];
            loop {
                let n = stream.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    break;
                }
                req.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&req);
                if let Some((head, body)) = text.split_once("\r\n\r\n") {
                    let is_chunked = head.to_ascii_lowercase().contains("transfer-encoding: chunked");
                    if is_chunked {
                        if body.ends_with("0\r\n\r\n") {
                            break;
                        }
                    } else if let Some(cl) = head.lines().find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        k.eq_ignore_ascii_case("content-length")
                            .then(|| v.trim().parse::<usize>().ok())
                            .flatten()
                    }) {
                        if body.len() >= cl {
                            break;
                        }
                    } else {
                        break;
                    }
                }
            }
            let _ = tx.send(String::from_utf8_lossy(&req).into_owned());
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
        }
    });
    (port, rx)
}

#[test]
fn injects_real_api_key_for_valid_proxy_token_and_rejects_wrong_token() {
    let (port, rx) = mock_upstream();
    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let sock = dir.path().join("vault-proxy.sock");
    let secret = secret_var("ANTHROPIC_API_KEY", "sk-ant-real-secret-value");
    let handle =
        VaultProxyHandle::start_with_upstreams(sock.clone(), &[secret], loopback_upstreams(port)).unwrap();

    // 1. Wrong dummy token must be rejected with 403 and never leak real key.
    let bad_resp = send_unix(
        &sock,
        "POST /anthropic/v1/messages HTTP/1.1\r\nHost: 127.0.0.1\r\nx-api-key: wrong\r\nContent-Length: 0\r\n\r\n",
    );
    assert!(bad_resp.starts_with("HTTP/1.1 403 "), "{bad_resp}");
    assert!(
        bad_resp.contains("Content-Type: application/json\r\n"),
        "{bad_resp}"
    );
    let (_, bad_body) = bad_resp.split_once("\r\n\r\n").unwrap();
    let bad_json: serde_json::Value = serde_json::from_str(bad_body).unwrap();
    assert_eq!(bad_json["error"]["type"], "anclav_proxy_error");
    assert_eq!(bad_json["error"]["message"], "invalid proxy token");
    assert!(!bad_resp.contains("sk-ant-real-secret-value"));

    // 2. Valid dummy token gets real API key injected upstream.
    let good_resp = send_unix(
        &sock,
        &format!(
            "POST /anthropic/v1/messages HTTP/1.1\r\nHost: 127.0.0.1\r\nx-api-key: sk-local-{}\r\n\
             X-HTTP-Method-Override: DELETE\r\nX-HTTP-Method: DELETE\r\nX-Method-Override: DELETE\r\n\
             Content-Length: 2\r\n\r\n{{}}",
            handle.token()
        ),
    );
    assert!(good_resp.starts_with("HTTP/1.1 200 OK"), "{good_resp}");
    assert!(good_resp.ends_with("ok"), "{good_resp}");

    let received = rx.recv().unwrap();
    assert!(received.starts_with("POST /v1/messages HTTP/1.1"), "{received}");
    assert!(
        received.contains("x-api-key: sk-ant-real-secret-value\r\n"),
        "real key injected: {received}"
    );
    assert!(
        !received.contains(handle.token()),
        "dummy token stripped before upstream: {received}"
    );
    assert!(
        !received.to_ascii_lowercase().contains("override") && !received.contains("DELETE"),
        "method overrides never reach the provider: {received}"
    );

    // 3. Request journal records metadata (status 200, method, path) without leaking secrets.
    let rows = handle.journal_rows(0);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].method, "POST");
    assert_eq!(rows[0].path, "/v1/messages");
    assert_eq!(rows[0].provider, "anthropic");
    assert_eq!(rows[0].status, Some(200));
    let json = serde_json::to_string(&rows[0]).unwrap();
    assert!(!json.contains("sk-ant-real-secret-value"));
    assert!(!json.contains(handle.token()));
}

#[test]
fn forwards_chunked_transfer_encoding_requests_and_rejects_unknown_transfer_coding() {
    let (port, rx) = mock_upstream();
    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let sock = dir.path().join("vault-proxy-chunked.sock");
    let secret = secret_var("OPENAI_API_KEY", "sk-openai-real");
    let handle =
        VaultProxyHandle::start_with_upstreams(sock.clone(), &[secret], loopback_upstreams(port)).unwrap();

    // 1. Unsupported transfer-encoding fails with 501.
    let bad_resp = send_unix(
        &sock,
        &format!(
            "POST /openai/v1/responses HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer sk-local-{}\r\nTransfer-Encoding: gzip, chunked\r\n\r\n",
            handle.token()
        ),
    );
    assert!(bad_resp.starts_with("HTTP/1.1 501 "), "{bad_resp}");

    // 2. Standard Transfer-Encoding: chunked forwards complete multi-chunk body.
    let good_resp = send_unix(
        &sock,
        &format!(
            "POST /openai/v1/responses HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer sk-local-{}\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n",
            handle.token()
        ),
    );
    assert!(good_resp.starts_with("HTTP/1.1 200 OK"), "{good_resp}");

    let received = rx.recv().unwrap();
    assert!(received.contains("Transfer-Encoding: chunked\r\n"), "{received}");
    assert!(
        received.contains("5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n"),
        "{received}"
    );
    assert!(
        received.contains("Authorization: Bearer sk-openai-real\r\n"),
        "{received}"
    );
    assert_eq!(handle.journal_rows(0).len(), 1);
}

#[test]
fn nonblocking_listener_serves_delayed_writes_without_wouldblock() {
    let (port, rx) = mock_upstream();
    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let sock = dir.path().join("vault-proxy-slow.sock");
    let secret = secret_var("ANTHROPIC_API_KEY", "sk-ant-delayed");
    let handle =
        VaultProxyHandle::start_with_upstreams(sock.clone(), &[secret], loopback_upstreams(port)).unwrap();

    let mut client = UnixStream::connect(&sock).unwrap();
    // Delay between writing the request line, headers, and body: would fail with EAGAIN
    // on macOS if accepted stream inherited O_NONBLOCK from the listener.
    client
        .write_all(b"POST /anthropic/v1/messages?beta=1 HTTP/1.1\r\n")
        .unwrap();
    thread::sleep(std::time::Duration::from_millis(30));
    client
        .write_all(
            format!(
                "Host: 127.0.0.1\r\nx-api-key: sk-local-{}\r\nContent-Length: 4\r\n\r\n",
                handle.token()
            )
            .as_bytes(),
        )
        .unwrap();
    thread::sleep(std::time::Duration::from_millis(30));
    client.write_all(b"ping").unwrap();

    let mut resp = String::new();
    client.read_to_string(&mut resp).unwrap();
    assert!(resp.starts_with("HTTP/1.1 200 OK"), "{resp}");
    let received = rx.recv().unwrap();
    assert!(
        received.starts_with("POST /v1/messages?beta=1 HTTP/1.1\r\n"),
        "{received}"
    );
    assert!(received.ends_with("ping"), "{received}");
}

#[test]
fn rejects_duplicate_content_length_route_bypass_and_bare_cr() {
    let (port, _rx) = mock_upstream();
    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let sock = dir.path().join("vault-proxy-strict.sock");
    let secret = secret_var("ANTHROPIC_API_KEY", "sk-ant-strict");
    let handle =
        VaultProxyHandle::start_with_upstreams(sock.clone(), &[secret], loopback_upstreams(port)).unwrap();

    // 1. Duplicate / conflicting Content-Length rejected with 400.
    let dup = send_unix(
        &sock,
        &format!(
            "POST /anthropic/v1/messages HTTP/1.1\r\nHost: 127.0.0.1\r\nx-api-key: sk-local-{}\r\nContent-Length: 2\r\nContent-Length: 4\r\n\r\n{{}}",
            handle.token()
        ),
    );
    assert!(dup.starts_with("HTTP/1.1 400 "), "{dup}");

    // 2. Route prefix bypass `/anthropichttp://evil.com` rejected with 404.
    let bypass = send_unix(
        &sock,
        &format!(
            "POST /anthropichttp://evil.example/v1 HTTP/1.1\r\nHost: 127.0.0.1\r\nx-api-key: sk-local-{}\r\nContent-Length: 0\r\n\r\n",
            handle.token()
        ),
    );
    assert!(bypass.starts_with("HTTP/1.1 404 "), "{bypass}");

    // 3. Bare CR inside header value rejected with 400.
    let bare_cr = send_unix(
        &sock,
        &format!(
            "POST /anthropic/v1/messages HTTP/1.1\r\nHost: 127.0.0.1\r\nx-api-key: sk-local-{}\r\nX-Test: a\rb\r\nContent-Length: 0\r\n\r\n",
            handle.token()
        ),
    );
    assert!(bare_cr.starts_with("HTTP/1.1 400 "), "{bare_cr}");
}

/// A stand-in for `ssh`: records its arguments, reads the request head and its
/// 2-byte body, answers `200`.
const FAKE_SSH: &str = "#!/bin/sh\n\
printf '%s\\n' \"$@\" > \"$ARGS_OUT\"\n\
cr=$(printf '\\r')\n\
while IFS= read -r line; do [ \"$line\" = \"$cr\" ] && break; done\n\
dd bs=1 count=2 >/dev/null 2>&1\n\
printf 'HTTP/1.1 200 OK\\r\\nContent-Length: 2\\r\\nConnection: close\\r\\n\\r\\nok'\n";

#[test]
fn upstream_requests_leave_from_the_server_never_from_here() {
    use std::os::unix::fs::PermissionsExt as _;

    let direct_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let direct_port = direct_listener.local_addr().unwrap().port();
    direct_listener.set_nonblocking(true).unwrap();

    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let ssh = dir.path().join("ssh");
    std::fs::write(&ssh, FAKE_SSH).unwrap();
    std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
    let args_out = dir.path().join("args");
    let (bin, out) = (dir.path().to_path_buf(), args_out.clone());
    let from_server: ServerCall = std::sync::Arc::new(move |host: &str, port: u16| Call {
        program: bin.join("ssh"),
        args: vec![
            "-W".into(),
            format!("{host}:{port}").into(),
            "--".into(),
            "vps.example".into(),
        ],
        env: vec![
            ("PATH".into(), "/usr/bin:/bin".into()),
            ("ARGS_OUT".into(), out.clone().into()),
        ],
        staged_key: None,
    });

    let sock = dir.path().join("vault-proxy.sock");
    let upstreams = loopback_upstreams(direct_port);
    let secret = secret_var("ANTHROPIC_API_KEY", "sk-ant-routed");
    let handle = VaultProxyHandle::start_with(
        sock.clone(),
        &[secret],
        upstreams,
        UpstreamDialer::Server(from_server),
    )
    .unwrap();

    let resp = send_unix(
        &sock,
        &format!(
            "POST /anthropic/v1/messages HTTP/1.1\r\nHost: 127.0.0.1\r\nx-api-key: sk-local-{}\r\nContent-Length: 2\r\n\r\n{{}}",
            handle.token()
        ),
    );
    assert!(resp.starts_with("HTTP/1.1 200 "), "{resp}");

    let args = std::fs::read_to_string(&args_out).unwrap();
    assert_eq!(args, format!("-W\n127.0.0.1:{direct_port}\n--\nvps.example\n"));
    assert_eq!(
        direct_listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock,
        "the vault proxy never dials the API from this computer"
    );
}

#[test]
fn only_a_plain_upstream_host_reaches_the_ssh_command_line() {
    let from_server: ServerCall = std::sync::Arc::new(|_: &str, _: u16| Call {
        program: crate::command::host_program("ssh"),
        args: Vec::new(),
        env: Vec::new(),
        staged_key: None,
    });
    let dialer = UpstreamDialer::Server(from_server);
    for host in ["-oProxyCommand=x", "a b", "", ".x", "a;b"] {
        assert!(dialer.connect(host, 443).is_err(), "{host}");
    }
}

#[test]
fn accepts_legacy_anclav_proxy_token_prefix_for_backward_compatibility() {
    let (port, rx) = mock_upstream_n(2);
    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let sock = dir.path().join("vault-proxy-legacy.sock");
    let secrets = [
        secret_var("ANTHROPIC_API_KEY", "sk-ant-legacy-ok"),
        secret_var("OPENAI_API_KEY", "sk-oai-legacy-ok"),
    ];
    let handle =
        VaultProxyHandle::start_with_upstreams(sock.clone(), &secrets, loopback_upstreams(port)).unwrap();

    let bad = send_unix(
        &sock,
        "POST /anthropic/v1/messages HTTP/1.1\r\nHost: 127.0.0.1\r\nx-api-key: anclav-proxy-wrong\r\nContent-Length: 0\r\n\r\n",
    );
    assert!(bad.starts_with("HTTP/1.1 403 "), "{bad}");
    let ant = send_unix(
        &sock,
        &format!(
            "POST /anthropic/v1/messages HTTP/1.1\r\nHost: 127.0.0.1\r\nx-api-key: anclav-proxy-{}\r\nContent-Length: 2\r\n\r\n{{}}",
            handle.token()
        ),
    );
    assert!(ant.starts_with("HTTP/1.1 200 OK"), "{ant}");
    let got_ant = rx.recv().unwrap();
    assert!(got_ant.contains("x-api-key: sk-ant-legacy-ok\r\n") && !got_ant.contains(handle.token()));
    let oai = send_unix(
        &sock,
        &format!(
            "POST /openai/v1/responses HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer anclav-proxy-{}\r\nContent-Length: 2\r\n\r\n{{}}",
            handle.token()
        ),
    );
    assert!(oai.starts_with("HTTP/1.1 200 OK"), "{oai}");
    assert!(rx.recv().unwrap().contains("Authorization: Bearer sk-oai-legacy-ok\r\n"));
}
