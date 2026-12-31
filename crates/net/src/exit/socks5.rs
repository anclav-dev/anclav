//! SOCKS5 client side (RFC 1928, user/password from RFC 1929). Names go to the
//! proxy as names, so the proxy resolves them and nothing is looked up here.

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use zeroize::Zeroizing;

use super::{Auth, ExitError, Host, ProxyAnswer, Target};
use crate::Why;

pub(super) const VERSION: u8 = 5;
pub(super) const NO_AUTH: u8 = 0;
pub(super) const USER_PASSWORD: u8 = 2;
pub(super) const NO_ACCEPTABLE: u8 = 0xFF;
const USER_PASSWORD_VERSION: u8 = 1;
const CMD_CONNECT: u8 = 1;
const ATYP_V4: u8 = 1;
const ATYP_NAME: u8 = 3;
const ATYP_V6: u8 = 4;

fn proxy(msg: impl Into<String>) -> ExitError {
    ExitError::Proxy(msg.into())
}

pub(super) fn reply_text(code: u8) -> &'static str {
    match code {
        1 => "general failure",
        2 => "not allowed by its rules",
        3 => "network unreachable",
        4 => "host unreachable",
        5 => "connection refused",
        6 => "TTL expired",
        7 => "command not supported",
        8 => "address type not supported",
        _ => "unknown reply",
    }
}

/// Small for a length byte; the domain layer checks this when the exit is set.
fn length_byte(s: &str, what: &str) -> Result<u8, ExitError> {
    u8::try_from(s.len()).map_err(|_| proxy(format!("{what} is longer than 255 bytes")))
}

async fn login<S: AsyncRead + AsyncWrite + Unpin>(s: &mut S, auth: &Auth) -> Result<(), ExitError> {
    let mut msg = Zeroizing::new(vec![
        USER_PASSWORD_VERSION,
        length_byte(&auth.user, "the user name")?,
    ]);
    msg.extend_from_slice(auth.user.as_bytes());
    msg.push(length_byte(&auth.password, "the password")?);
    msg.extend_from_slice(auth.password.as_bytes());
    s.write_all(msg.as_slice()).await?;
    s.flush().await?;
    drop(msg);
    let mut status = [0u8; 2];
    s.read_exact(&mut status).await?;
    if status[0] != USER_PASSWORD_VERSION {
        return Err(proxy("invalid SOCKS5 authentication reply"));
    }
    if status[1] != 0 {
        return Err(ExitError::down(Why::ProxyLoginRefused));
    }
    Ok(())
}

/// Asks the proxy for a connection to `target`; returns the stream carrying it.
pub async fn handshake<S: AsyncRead + AsyncWrite + Unpin>(
    mut s: S,
    target: &Target,
    auth: Option<&Auth>,
) -> Result<S, ExitError> {
    let greeting: &[u8] = if auth.is_some() {
        &[VERSION, 1, USER_PASSWORD]
    } else {
        &[VERSION, 1, NO_AUTH]
    };
    s.write_all(greeting).await?;
    s.flush().await?;
    let mut choice = [0u8; 2];
    s.read_exact(&mut choice).await?;
    if choice[0] != VERSION {
        return Err(proxy("not a SOCKS5 proxy"));
    }
    match (choice[1], auth) {
        (NO_AUTH, None) => {}
        (USER_PASSWORD, Some(a)) => login(&mut s, a).await?,
        (NO_ACCEPTABLE | USER_PASSWORD, None) => {
            return Err(ExitError::down(Why::ProxyWantsLogin));
        }
        (NO_ACCEPTABLE | NO_AUTH, Some(_)) => {
            return Err(ExitError::down(Why::ProxyAuthUnsupported));
        }
        _ => return Err(proxy("the proxy chose an unknown login method")),
    }

    let mut req = vec![VERSION, CMD_CONNECT, 0];
    match &target.host {
        Host::Name(n) => {
            req.extend_from_slice(&[ATYP_NAME, length_byte(n, "the name")?]);
            req.extend_from_slice(n.as_bytes());
        }
        Host::Ip(ip) => {
            req.push(ATYP_V4);
            req.extend_from_slice(&ip.octets());
        }
    }
    req.extend_from_slice(&target.port.to_be_bytes());
    s.write_all(&req).await?;
    s.flush().await?;

    let mut head = [0u8; 4];
    s.read_exact(&mut head).await?;
    if head[0] != VERSION || head[2] != 0 {
        return Err(proxy("invalid SOCKS5 CONNECT reply"));
    }
    if head[1] != 0 {
        return Err(ExitError::Answered(ProxyAnswer::Socks5(head[1])));
    }
    let addr_len = match head[3] {
        ATYP_V4 => 4,
        ATYP_V6 => 16,
        ATYP_NAME => usize::from(s.read_u8().await?),
        _ => return Err(proxy("malformed reply")),
    };
    // The address the proxy bound for us, then its port: not needed.
    let mut bound = vec![0u8; addr_len + 2];
    s.read_exact(&mut bound).await?;
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{DuplexStream, duplex};

    /// A SOCKS5 server for one connection: checks the login if `creds` is set and
    /// returns the requested destination as "atyp host:port".
    async fn serve_one(mut s: DuplexStream, creds: Option<(&str, &str)>, reply: u8) -> String {
        let mut head = [0u8; 2];
        s.read_exact(&mut head).await.unwrap();
        let mut methods = vec![0u8; usize::from(head[1])];
        s.read_exact(&mut methods).await.unwrap();
        if let Some((user, pass)) = creds {
            assert_eq!(methods, [USER_PASSWORD]);
            s.write_all(&[VERSION, USER_PASSWORD]).await.unwrap();
            let mut v = [0u8; 2];
            s.read_exact(&mut v).await.unwrap();
            let mut u = vec![0u8; usize::from(v[1])];
            s.read_exact(&mut u).await.unwrap();
            let mut p = vec![0u8; usize::from(s.read_u8().await.unwrap())];
            s.read_exact(&mut p).await.unwrap();
            let ok = u == user.as_bytes() && p == pass.as_bytes();
            s.write_all(&[1, u8::from(!ok)]).await.unwrap();
            if !ok {
                return "refused".into();
            }
        } else {
            s.write_all(&[VERSION, NO_AUTH]).await.unwrap();
        }
        let mut req = [0u8; 4];
        s.read_exact(&mut req).await.unwrap();
        let host = if req[3] == ATYP_NAME {
            let mut n = vec![0u8; usize::from(s.read_u8().await.unwrap())];
            s.read_exact(&mut n).await.unwrap();
            format!("name {}", String::from_utf8(n).unwrap())
        } else {
            let mut a = [0u8; 4];
            s.read_exact(&mut a).await.unwrap();
            format!("ip {}", std::net::Ipv4Addr::from(a))
        };
        let port = s.read_u16().await.unwrap();
        s.write_all(&[VERSION, reply, 0, ATYP_V4, 0, 0, 0, 0, 0, 0])
            .await
            .unwrap();
        s.write_all(b"banner").await.unwrap();
        format!("{host}:{port}")
    }

    fn name(n: &str, port: u16) -> Target {
        Target {
            host: Host::Name(n.into()),
            port,
        }
    }

    #[tokio::test]
    async fn names_are_sent_to_the_proxy_with_the_login() {
        let (client, server) = duplex(1024);
        let server = tokio::spawn(serve_one(server, Some(("u", "p")), 0));
        let auth = Auth {
            user: "u".into(),
            password: "p".into(),
        };
        let mut s = handshake(client, &name("example.com", 443), Some(&auth))
            .await
            .unwrap();
        assert_eq!(server.await.unwrap(), "name example.com:443");
        let mut banner = [0u8; 6];
        s.read_exact(&mut banner).await.unwrap();
        assert_eq!(&banner, b"banner");
    }

    #[tokio::test]
    async fn addresses_go_as_ipv4_without_a_login() {
        let (client, server) = duplex(1024);
        let server = tokio::spawn(serve_one(server, None, 0));
        let t = Target {
            host: Host::Ip("1.2.3.4".parse().unwrap()),
            port: 80,
        };
        handshake(client, &t, None).await.unwrap();
        assert_eq!(server.await.unwrap(), "ip 1.2.3.4:80");
    }

    #[tokio::test]
    async fn a_wrong_password_and_a_refused_connection_are_errors_without_secrets() {
        let (client, server) = duplex(1024);
        tokio::spawn(serve_one(server, Some(("u", "right")), 0));
        let auth = Auth {
            user: "u".into(),
            password: "wrong-secret".into(),
        };
        let err = handshake(client, &name("example.com", 443), Some(&auth))
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("refused the user name"), "{err}");
        assert!(!err.contains("wrong-secret"));

        let (client, server) = duplex(1024);
        tokio::spawn(serve_one(server, None, 5));
        let err = handshake(client, &name("example.com", 443), None)
            .await
            .unwrap_err();
        assert_eq!(
            err.to_string(),
            "proxy: the proxy answered 5 (connection refused)"
        );
    }

    #[tokio::test]
    async fn credentials_require_password_auth_and_well_formed_replies() {
        let auth = Auth {
            user: "u".into(),
            password: "p".into(),
        };
        for (reply, why) in [
            (vec![VERSION, NO_AUTH], Why::ProxyAuthUnsupported),
            (vec![VERSION, NO_ACCEPTABLE], Why::ProxyAuthUnsupported),
            (vec![VERSION, USER_PASSWORD, 9, 0], Why::ProxyFailed),
            (
                vec![VERSION, USER_PASSWORD, 1, 0, 4, 0, 0, ATYP_V4],
                Why::ProxyFailed,
            ),
            (
                vec![VERSION, USER_PASSWORD, 1, 0, VERSION, 0, 1, ATYP_V4],
                Why::ProxyFailed,
            ),
        ] {
            let (client, mut server) = duplex(1024);
            server.write_all(&reply).await.unwrap();
            server.shutdown().await.unwrap();
            let err = handshake(client, &name("example.com", 443), Some(&auth))
                .await
                .unwrap_err();
            assert_eq!(err.why(), why);
            let mut sent = Vec::new();
            server.read_to_end(&mut sent).await.unwrap();
            assert_eq!(&sent[..3], &[VERSION, 1, USER_PASSWORD]);
            if reply.len() == 2 {
                assert_eq!(sent.len(), 3);
            }
            if reply.len() == 4 {
                assert_eq!(sent.len(), 8);
            }
        }
    }

    #[tokio::test]
    async fn proxy_requiring_auth_without_credentials_returns_proxy_wants_login() {
        for reply_method in [NO_ACCEPTABLE, USER_PASSWORD] {
            let (client, mut server) = duplex(1024);
            tokio::spawn(async move {
                let mut head = [0u8; 3];
                server.read_exact(&mut head).await.unwrap();
                server.write_all(&[VERSION, reply_method]).await.unwrap();
            });
            let err = handshake(client, &name("example.com", 443), None)
                .await
                .unwrap_err();
            assert_eq!(err.why(), Why::ProxyWantsLogin);
            assert!(err.exit_down());
        }
    }
}
