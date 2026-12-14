#![allow(clippy::unwrap_used, reason = "tests fail on purpose")]

use std::fs;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use tempfile::TempDir;

use super::http::MAX_HEADER_BYTES;
use super::net::Policy;
use super::{ProxyServer, parse_cli_args};

struct RunningProxy {
    _dir: TempDir,
    sock: PathBuf,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl RunningProxy {
    fn start(policy: Policy) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("proxy.sock");
        let server = ProxyServer::bind(&sock, None, policy).unwrap();
        let stop = server.stop_handle();
        let handle = thread::spawn(move || {
            let _ = server.serve();
        });
        Self {
            _dir: dir,
            sock,
            stop,
            handle: Some(handle),
        }
    }

    fn connect(&self) -> UnixStream {
        let s = UnixStream::connect(&self.sock).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        s.set_write_timeout(Some(Duration::from_secs(5))).unwrap();
        s
    }
}

impl Drop for RunningProxy {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = UnixStream::connect(&self.sock);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

#[test]
fn socket_binds_with_0600_unlinks_stale_and_cleans_up_on_drop() {
    let dir = tempfile::tempdir().unwrap();
    let sock = dir.path().join("builder.sock");
    let pidfile = dir.path().join("builder.pid");

    // Pre-create a stale Unix socket at the same path.
    let stale = std::os::unix::net::UnixListener::bind(&sock).unwrap();
    drop(stale);
    assert!(sock.exists());

    {
        let server = ProxyServer::bind(&sock, Some(&pidfile), Policy::PublicOnly).unwrap();
        let mode = fs::metadata(&sock).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        assert!(pidfile.exists());
        let pid_text = fs::read_to_string(&pidfile).unwrap();
        assert_eq!(pid_text.trim(), std::process::id().to_string());
        drop(server);
    }

    assert!(!sock.exists(), "socket must be removed on drop");
    assert!(!pidfile.exists(), "pidfile must be removed on drop");
}

#[test]
fn refuses_to_unlink_regular_file_at_socket_path() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("not-a-socket");
    fs::write(&path, b"keep me").unwrap();
    let err = ProxyServer::bind(&path, None, Policy::PublicOnly).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read(&path).unwrap(), b"keep me");
}

#[test]
fn creates_private_parent_dir_and_rejects_symlink_pidfile() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("private-run");
    let sock = sub.join("proxy.sock");
    let target = dir.path().join("victim.txt");
    fs::write(&target, b"untouched").unwrap();
    let sym = dir.path().join("pid.link");
    std::os::unix::fs::symlink(&target, &sym).unwrap();

    let err = ProxyServer::bind(&sock, Some(&sym), Policy::PublicOnly).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
    assert!(sym.is_symlink(), "pre-existing symlink must not be deleted");
    assert_eq!(fs::read(&target).unwrap(), b"untouched");
    let dir_mode = fs::metadata(&sub).unwrap().permissions().mode() & 0o777;
    assert_eq!(dir_mode, 0o700);
}

#[test]
fn connect_tunnel_relays_bidirectional_bytes_with_half_close() {
    let upstream = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = upstream.local_addr().unwrap().port();
    let up_thread = thread::spawn(move || {
        let (mut conn, _) = upstream.accept().unwrap();
        let mut received = Vec::new();
        conn.read_to_end(&mut received).unwrap();
        assert_eq!(received, b"pipelined-hello world");
        conn.write_all(b"tunnel-reply").unwrap();
    });

    let proxy = RunningProxy::start(Policy::AllowAll);
    let mut client = proxy.connect();
    let req = format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\npipelined-");
    client.write_all(req.as_bytes()).unwrap();

    // Read the 200 Connection Established header before sending the rest.
    let mut resp_head = Vec::new();
    let mut byte = [0u8; 1];
    while !resp_head.ends_with(b"\r\n\r\n") {
        client.read_exact(&mut byte).unwrap();
        resp_head.push(byte[0]);
    }
    let status = String::from_utf8(resp_head).unwrap();
    assert!(status.starts_with("HTTP/1.1 200 "), "got: {status}");

    client.write_all(b"hello world").unwrap();
    client.shutdown(Shutdown::Write).unwrap();

    let mut reply = Vec::new();
    client.read_to_end(&mut reply).unwrap();
    assert_eq!(reply, b"tunnel-reply");
    up_thread.join().unwrap();
}

#[test]
fn http_forward_rewrites_request_strips_hop_by_hop_and_forwards_body() {
    let upstream = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = upstream.local_addr().unwrap().port();
    let up_thread = thread::spawn(move || {
        let (mut conn, _) = upstream.accept().unwrap();
        let mut req_bytes = Vec::new();
        conn.read_to_end(&mut req_bytes).unwrap();
        let req_text = String::from_utf8(req_bytes).unwrap();
        assert!(req_text.starts_with("POST /upload?x=1 HTTP/1.1\r\n"));
        assert!(!req_text.to_ascii_lowercase().contains("proxy-connection"));
        assert!(!req_text.to_ascii_lowercase().contains("proxy-authorization"));
        assert!(req_text.contains(&format!("Host: 127.0.0.1:{port}\r\n")));
        assert!(req_text.contains("Connection: close\r\n"));
        assert!(req_text.ends_with("\r\n\r\npayload-bytes"));
        conn.write_all(b"HTTP/1.1 201 Created\r\nContent-Length: 2\r\n\r\nok")
            .unwrap();
    });

    let proxy = RunningProxy::start(Policy::AllowAll);
    let mut client = proxy.connect();
    let req = format!(
        "POST http://127.0.0.1:{port}/upload?x=1 HTTP/1.1\r\n\
         Proxy-Connection: keep-alive\r\n\
         Proxy-Authorization: secret\r\n\
         Content-Length: 13\r\n\r\n\
         payload-bytes"
    );
    client.write_all(req.as_bytes()).unwrap();
    client.shutdown(Shutdown::Write).unwrap();

    let mut resp = String::new();
    client.read_to_string(&mut resp).unwrap();
    assert!(resp.starts_with("HTTP/1.1 201 Created\r\n"));
    assert!(resp.ends_with("\r\n\r\nok"));
    up_thread.join().unwrap();
}

#[test]
fn http_forward_supports_get_and_head_without_client_half_close() {
    let upstream = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = upstream.local_addr().unwrap().port();
    let up_thread = thread::spawn(move || {
        for expected in ["GET /debian/InRelease HTTP/1.1\r\n", "HEAD /pkg.deb HTTP/1.1\r\n"] {
            let (mut conn, _) = upstream.accept().unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 256];
            while !buf.ends_with(b"\r\n\r\n") {
                let n = conn.read(&mut chunk).unwrap();
                assert!(n > 0);
                buf.extend_from_slice(&chunk[..n]);
            }
            let text = String::from_utf8(buf).unwrap();
            assert!(text.starts_with(expected), "got: {text}");
            if expected.starts_with("GET") {
                conn.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\ndata")
                    .unwrap();
            } else {
                conn.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1024\r\n\r\n")
                    .unwrap();
            }
        }
    });

    let proxy = RunningProxy::start(Policy::AllowAll);
    let mut c1 = proxy.connect();
    write!(
        c1,
        "GET http://127.0.0.1:{port}/debian/InRelease HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"
    )
    .unwrap();
    let mut r1 = String::new();
    c1.read_to_string(&mut r1).unwrap();
    assert!(r1.ends_with("\r\n\r\ndata"));

    let mut c2 = proxy.connect();
    write!(
        c2,
        "HEAD http://127.0.0.1:{port}/pkg.deb HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"
    )
    .unwrap();
    let mut r2 = String::new();
    c2.read_to_string(&mut r2).unwrap();
    assert!(r2.starts_with("HTTP/1.1 200 OK\r\n"));
    assert!(r2.contains("Content-Length: 1024\r\n"));
    up_thread.join().unwrap();
}

#[test]
fn bodyless_request_drops_pipelined_bytes_and_chunked_unblocks_promptly() {
    let upstream = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = upstream.local_addr().unwrap().port();
    let up_thread = thread::spawn(move || {
        // 1. Bodyless GET: verify no pipelined bytes arrive even after a short wait.
        let (mut c1, _) = upstream.accept().unwrap();
        c1.set_read_timeout(Some(Duration::from_millis(80))).unwrap();
        let mut buf = Vec::new();
        let mut chunk = [0u8; 512];
        while let Ok(n) = c1.read(&mut chunk) {
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&chunk[..n]);
        }
        let req1 = String::from_utf8(buf).unwrap();
        assert!(req1.starts_with("GET /first HTTP/1.1\r\n"));
        assert!(!req1.contains("SMUGGLED"), "pipelined bytes leaked: {req1}");
        c1.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")
            .unwrap();
        drop(c1);

        // 2. Chunked POST: upstream replies immediately without waiting for EOF.
        let (mut c2, _) = upstream.accept().unwrap();
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            let n = c2.read(&mut chunk).unwrap();
            assert!(n > 0);
            head.extend_from_slice(&chunk[..n]);
        }
        c2.write_all(b"HTTP/1.1 413 Too Large\r\nContent-Length: 0\r\n\r\n")
            .unwrap();
    });

    let proxy = RunningProxy::start(Policy::AllowAll);
    // Pipelined bytes on a bodyless GET must not reach upstream.
    let mut c1 = proxy.connect();
    write!(
        c1,
        "GET http://127.0.0.1:{port}/first HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n\
         GET /SMUGGLED HTTP/1.1\r\nHost: evil\r\n\r\n"
    )
    .unwrap();
    let mut r1 = String::new();
    c1.read_to_string(&mut r1).unwrap();
    assert!(r1.ends_with("\r\n\r\nok"));

    // Chunked POST without client half-close must complete promptly (no 300s hang).
    let mut c2 = proxy.connect();
    write!(
        c2,
        "POST http://127.0.0.1:{port}/up HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n"
    )
    .unwrap();
    let mut r2 = String::new();
    c2.read_to_string(&mut r2).unwrap();
    assert!(r2.starts_with("HTTP/1.1 413 "));
    up_thread.join().unwrap();
}

#[test]
fn rejects_smuggling_headers_end_to_end_with_400() {
    let proxy = RunningProxy::start(Policy::PublicOnly);
    let cases = [
        "GET http://example.com/ HTTP/1.1\r\nX-A: 1\nX-B: 2\r\n\r\n",
        "POST http://example.com/ HTTP/1.1\r\nTransfer-Encoding : chunked\r\n\r\n",
        "POST http://example.com/ HTTP/1.1\r\nTransfer-Encoding: chunked\r\nContent-Length: 4\r\n\r\n",
    ];
    for req in cases {
        let mut c = proxy.connect();
        c.write_all(req.as_bytes()).unwrap();
        let mut resp = String::new();
        c.read_to_string(&mut resp).unwrap();
        assert!(resp.starts_with("HTTP/1.1 400 "), "got: {resp}");
    }
}

#[test]
fn rejects_oversized_request_headers() {
    let proxy = RunningProxy::start(Policy::PublicOnly);
    let mut client = proxy.connect();
    let mut huge = String::from("GET http://example.com/ HTTP/1.1\r\nX-Pad: ");
    huge.push_str(&"a".repeat(MAX_HEADER_BYTES + 128));
    huge.push_str("\r\n\r\n");
    let _ = client.write_all(huge.as_bytes());
    let _ = client.shutdown(Shutdown::Write);

    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    loop {
        match client.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => break,
            Err(e) => assert_eq!(e.kind(), std::io::ErrorKind::ConnectionReset, "{e}"),
        }
    }
    let resp = String::from_utf8_lossy(&buf);
    assert!(resp.starts_with("HTTP/1.1 431 "), "expected 431, got: {resp}");
}

#[test]
fn blocks_loopback_rfc1918_link_local_and_ula_ssrf() {
    let proxy = RunningProxy::start(Policy::PublicOnly);
    let probes = [
        "CONNECT 127.0.0.1:22 HTTP/1.1\r\nHost: 127.0.0.1:22\r\n\r\n",
        "CONNECT [::1]:22 HTTP/1.1\r\nHost: [::1]:22\r\n\r\n",
        "CONNECT [::ffff:127.0.0.1]:80 HTTP/1.1\r\nHost: [::ffff:127.0.0.1]:80\r\n\r\n",
        "CONNECT [64:ff9b::1]:443 HTTP/1.1\r\nHost: [64:ff9b::1]:443\r\n\r\n",
        "CONNECT [2002:7f00:1::1]:443 HTTP/1.1\r\nHost: [2002:7f00:1::1]:443\r\n\r\n",
        "CONNECT 10.0.0.1:443 HTTP/1.1\r\nHost: 10.0.0.1:443\r\n\r\n",
        "CONNECT 172.16.0.1:443 HTTP/1.1\r\nHost: 172.16.0.1:443\r\n\r\n",
        "CONNECT 192.168.1.1:443 HTTP/1.1\r\nHost: 192.168.1.1:443\r\n\r\n",
        "CONNECT 169.254.169.254:80 HTTP/1.1\r\nHost: 169.254.169.254:80\r\n\r\n",
        "CONNECT [fc00::1]:443 HTTP/1.1\r\nHost: [fc00::1]:443\r\n\r\n",
        "CONNECT [fe80::1]:443 HTTP/1.1\r\nHost: [fe80::1]:443\r\n\r\n",
        "GET http://localhost/secret HTTP/1.1\r\nHost: localhost\r\n\r\n",
        "GET http://169.254.169.254/latest/meta-data/ HTTP/1.1\r\nHost: 169.254.169.254\r\n\r\n",
    ];
    for req in probes {
        let mut client = proxy.connect();
        client.write_all(req.as_bytes()).unwrap();
        let mut resp = String::new();
        client.read_to_string(&mut resp).unwrap();
        assert!(
            resp.starts_with("HTTP/1.1 403 Forbidden\r\n"),
            "probe {req:?} expected 403, got: {resp:?}"
        );
    }
}

#[test]
fn parses_cli_args() {
    let args: Vec<String> = ["--socket", "/tmp/p.sock", "--pidfile=/tmp/p.pid"]
        .into_iter()
        .map(String::from)
        .collect();
    let (sock, pid) = parse_cli_args(&args).unwrap();
    assert_eq!(sock, PathBuf::from("/tmp/p.sock"));
    assert_eq!(pid, Some(PathBuf::from("/tmp/p.pid")));
    assert!(parse_cli_args(&[]).is_err());
}
