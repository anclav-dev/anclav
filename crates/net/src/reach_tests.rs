use std::collections::HashMap;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

use super::*;
use crate::exit::{Auth, Host, Proxy};

fn name(n: &str) -> Target {
    Target {
        host: Host::Name(n.into()),
        port: 443,
    }
}

/// An HTTP proxy on loopback that answers each `CONNECT` with the status
/// `answers` has for its host (200 when it has none). Never reads past the head.
async fn http_proxy(answers: HashMap<&'static str, u16>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let (s, _) = listener.accept().await.unwrap();
            let answers = answers.clone();
            tokio::spawn(async move {
                let mut r = BufReader::new(s);
                let mut line = String::new();
                r.read_line(&mut line).await.unwrap();
                let host = line
                    .split_whitespace()
                    .nth(1)
                    .unwrap()
                    .split(':')
                    .next()
                    .unwrap()
                    .to_owned();
                loop {
                    let mut l = String::new();
                    r.read_line(&mut l).await.unwrap();
                    if l == "\r\n" {
                        break;
                    }
                }
                let status = answers.get(host.as_str()).copied().unwrap_or(200);
                let answer = format!("HTTP/1.1 {status} X\r\n\r\n");
                r.get_mut().write_all(answer.as_bytes()).await.unwrap();
            });
        }
    });
    port
}

/// A SOCKS5 proxy on loopback with a login, answering each CONNECT by name
/// with the code `answers` has for it (0, granted, when it has none).
async fn socks_proxy(answers: HashMap<&'static str, u8>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let (s, _) = listener.accept().await.unwrap();
            let answers = answers.clone();
            tokio::spawn(socks_one(s, answers));
        }
    });
    port
}

async fn socks_one(mut s: TcpStream, answers: HashMap<&'static str, u8>) {
    let mut head = [0u8; 2];
    s.read_exact(&mut head).await.unwrap();
    let mut methods = vec![0u8; usize::from(head[1])];
    s.read_exact(&mut methods).await.unwrap();
    s.write_all(&[5, 2]).await.unwrap();
    let mut v = [0u8; 2];
    s.read_exact(&mut v).await.unwrap();
    let mut user = vec![0u8; usize::from(v[1])];
    s.read_exact(&mut user).await.unwrap();
    let mut pass = vec![0u8; usize::from(s.read_u8().await.unwrap())];
    s.read_exact(&mut pass).await.unwrap();
    let ok = user == b"u" && pass == b"p";
    s.write_all(&[1, u8::from(!ok)]).await.unwrap();
    if !ok {
        return;
    }
    let mut req = [0u8; 4];
    s.read_exact(&mut req).await.unwrap();
    assert_eq!(req[3], 3, "names go to the proxy as names");
    let mut host = vec![0u8; usize::from(s.read_u8().await.unwrap())];
    s.read_exact(&mut host).await.unwrap();
    let _port = s.read_u16().await.unwrap();
    let code = answers
        .get(String::from_utf8(host).unwrap().as_str())
        .copied()
        .unwrap_or(0);
    s.write_all(&[5, code, 0, 1, 0, 0, 0, 0, 0, 0]).await.unwrap();
}

fn login(user: &str, password: &str) -> Auth {
    Auth {
        user: user.into(),
        password: password.into(),
    }
}

#[tokio::test]
async fn a_socks_proxy_that_refuses_some_names_is_told_per_host() {
    let port = socks_proxy(HashMap::from([
        ("api.anthropic.com", 2),
        ("api.openai.com", 5),
        ("gone.example", 4),
        ("slow.example", 6),
    ]))
    .await;
    let exit = Exit::Socks5(Proxy::new("127.0.0.1", port, Some(login("u", "p"))).unwrap());
    let hosts = [
        "claude.ai",
        "api.anthropic.com",
        "api.openai.com",
        "gone.example",
        "slow.example",
    ];
    let found = reach(&exit, &hosts.map(name)).await;
    assert_eq!(found[0], Reached::Open);
    assert_eq!(
        found[1],
        Reached::Refused("the proxy answered 2 (not allowed by its rules)".into())
    );
    assert_eq!(
        found[2],
        Reached::Refused("the proxy answered 5 (connection refused)".into())
    );
    assert!(matches!(found[3], Reached::Unreachable(_)), "{:?}", found[3]);
    assert_eq!(found[4], Reached::TimedOut);
}

#[tokio::test]
async fn an_http_proxy_that_refuses_some_names_is_told_per_host() {
    let port = http_proxy(HashMap::from([
        ("api.anthropic.com", 403),
        ("gone.example", 502),
        ("slow.example", 504),
    ]))
    .await;
    let exit = Exit::Http(Proxy::new("127.0.0.1", port, None).unwrap());
    let hosts = [
        "platform.claude.com",
        "api.anthropic.com",
        "gone.example",
        "slow.example",
    ];
    let found = reach(&exit, &hosts.map(name)).await;
    assert_eq!(found[0], Reached::Open);
    assert_eq!(found[1], Reached::Refused("the proxy answered 403".into()));
    assert!(matches!(found[2], Reached::Unreachable(_)), "{:?}", found[2]);
    assert_eq!(found[3], Reached::TimedOut);
}

#[tokio::test]
async fn a_refused_login_or_a_proxy_that_is_not_there_is_the_exit_down_without_secrets() {
    let port = socks_proxy(HashMap::new()).await;
    let exit = Exit::Socks5(Proxy::new("127.0.0.1", port, Some(login("u", "wrong-secret"))).unwrap());
    let found = reach(&exit, &[name("claude.ai"), name("api.anthropic.com")]).await;
    for f in &found {
        assert!(
            matches!(f, Reached::ExitDown(Why::ProxyLoginRefused, detail) if !detail.contains("wrong-secret")),
            "{f:?}"
        );
    }

    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = closed.local_addr().unwrap().port();
    drop(closed);
    let exit = Exit::Http(Proxy::new("127.0.0.1", port, None).unwrap());
    let found = reach(&exit, &[name("claude.ai")]).await;
    assert!(
        matches!(&found[0], Reached::ExitDown(Why::ProxyUnreachable, _)),
        "{found:?}"
    );
}

#[tokio::test]
async fn many_hosts_come_back_in_their_order() {
    let refused: HashMap<&'static str, u16> = HashMap::from([("h3.example", 403), ("h7.example", 403)]);
    let port = http_proxy(refused).await;
    let exit = Exit::Http(Proxy::new("127.0.0.1", port, None).unwrap());
    let hosts: Vec<Target> = (0..10).map(|i| name(&format!("h{i}.example"))).collect();
    let found = reach(&exit, &hosts).await;
    for (i, f) in found.iter().enumerate() {
        assert_eq!(matches!(f, Reached::Refused(_)), i == 3 || i == 7, "{i}: {f:?}");
    }
}

#[tokio::test]
async fn no_exit_refuses_every_host() {
    let found = reach(&Exit::None, &[name("claude.ai")]).await;
    assert!(matches!(&found[0], Reached::Refused(_)), "{found:?}");
}
