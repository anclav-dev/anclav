use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::{ProxyProtocolProbe, is_http_status_line, probe_proxy_protocol};
use crate::entry::Entry;
use crate::exit::Proxy;
use crate::why::Why;

#[test]
fn http_status_line_parser_validates_version_and_code_bounds() {
    assert!(is_http_status_line(b"HTTP/1.1 200 Connection established\r\n"));
    assert!(is_http_status_line(
        b"HTTP/1.1 407 Proxy Authentication Required\r\n"
    ));
    assert!(is_http_status_line(b"HTTP/1.0 403 Forbidden\r\n"));
    assert!(is_http_status_line(b"HTTP/1.1 599\r\n"));
    assert!(!is_http_status_line(b"HTTP/1.1 099 Too Low\r\n"));
    assert!(!is_http_status_line(b"HTTP/1.1 600 Too High\r\n"));
    assert!(!is_http_status_line(b"HTTP/1.1 2000 Extra Digit\r\n"));
    assert!(!is_http_status_line(b"HTTP/2 200 OK\r\n"));
    assert!(!is_http_status_line(b"SSH-2.0-OpenSSH_9.0\r\n"));
}

#[tokio::test]
async fn detects_socks5_methods_without_sending_credentials() {
    for (reply_method, has_auth) in [
        (0x00u8, false),
        (0x00u8, true),
        (0x02u8, true),
        (0xFFu8, false),
        (0xFFu8, true),
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut head = [0u8; 2];
            sock.read_exact(&mut head).await.unwrap();
            assert_eq!(head[0], 0x05);
            let mut methods = vec![0u8; usize::from(head[1])];
            sock.read_exact(&mut methods).await.unwrap();
            if has_auth {
                assert_eq!(methods, vec![0x00, 0x02]);
            } else {
                assert_eq!(methods, vec![0x00]);
            }
            sock.write_all(&[0x05, reply_method]).await.unwrap();
            sock.flush().await.unwrap();
            // Client must close without sending credentials.
            let mut extra = [0u8; 16];
            let n = sock.read(&mut extra).await.unwrap();
            assert_eq!(n, 0, "SOCKS5 probe must never send credentials");
        });

        let res = probe_proxy_protocol(&Entry::Direct, "127.0.0.1", port, has_auth).await;
        assert_eq!(
            res,
            ProxyProtocolProbe::Socks5,
            "reply_method={reply_method:#x} has_auth={has_auth}"
        );
        server.await.unwrap();
    }
}

#[tokio::test]
async fn detects_http_after_proxy_closes_socks5_probe_without_credentials() {
    for status_line in [
        "HTTP/1.1 200 Connection established\r\n\r\n",
        "HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic\r\n\r\n",
        "HTTP/1.0 403 Forbidden\r\n\r\n",
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let reply = status_line.to_owned();
        let server = tokio::spawn(async move {
            // Connection 1: SOCKS5 greeting -> HTTP proxy drops connection immediately.
            let (mut s1, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 4];
            let _ = s1.read(&mut buf).await;
            drop(s1);

            // Connection 2: HTTP CONNECT probe -> verify no Proxy-Authorization header.
            let (mut s2, _) = listener.accept().await.unwrap();
            let mut req = vec![0u8; 512];
            let n = s2.read(&mut req).await.unwrap();
            let text = String::from_utf8_lossy(&req[..n]);
            assert!(text.starts_with("CONNECT example.com:443 HTTP/1.1\r\n"), "{text}");
            assert!(
                !text.to_ascii_lowercase().contains("proxy-authorization"),
                "HTTP probe must never send credentials: {text}"
            );
            s2.write_all(reply.as_bytes()).await.unwrap();
            s2.flush().await.unwrap();
        });

        let res = probe_proxy_protocol(&Entry::Direct, "127.0.0.1", port, true).await;
        assert_eq!(res, ProxyProtocolProbe::Http, "status={status_line}");
        server.await.unwrap();
    }
}

#[tokio::test]
async fn dead_proxy_and_non_proxy_return_unreachable() {
    let closed = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let closed_port = closed.local_addr().unwrap().port();
    drop(closed);

    let res = probe_proxy_protocol(&Entry::Direct, "127.0.0.1", closed_port, false).await;
    assert_eq!(
        res,
        ProxyProtocolProbe::Unreachable {
            why: Why::ProxyUnreachable
        }
    );

    // A TCP listener that speaks neither SOCKS5 nor HTTP (e.g. an SSH banner).
    let ssh_like = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ssh_port = ssh_like.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        for _ in 0..2 {
            let (mut sock, _) = ssh_like.accept().await.unwrap();
            let _ = sock.write_all(b"SSH-2.0-OpenSSH_9.6\r\n").await;
            let _ = sock.flush().await;
        }
    });
    let res = probe_proxy_protocol(&Entry::Direct, "127.0.0.1", ssh_port, false).await;
    assert_eq!(
        res,
        ProxyProtocolProbe::Unreachable {
            why: Why::ProxyFailed
        }
    );
    server.await.unwrap();
}

#[tokio::test]
async fn dead_entry_hop_returns_entry_down_with_zero_hits_on_live_target() {
    let dead_entry = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let dead_entry_port = dead_entry.local_addr().unwrap().port();
    drop(dead_entry);

    let live_target = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let target_port = live_target.local_addr().unwrap().port();
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_bg = Arc::clone(&hits);
    let watcher = tokio::spawn(async move {
        while let Ok((_sock, _)) = live_target.accept().await {
            hits_bg.fetch_add(1, Ordering::SeqCst);
        }
    });

    let entry = Entry::socks5(Proxy::new("127.0.0.1", dead_entry_port, None).unwrap());
    let res = probe_proxy_protocol(&entry, "127.0.0.1", target_port, false).await;
    watcher.abort();

    assert_eq!(
        res,
        ProxyProtocolProbe::EntryDown {
            why: Why::EntryUnreachable
        }
    );
    assert_eq!(
        hits.load(Ordering::SeqCst),
        0,
        "live target must receive zero direct connections when entry hop is down"
    );
}
