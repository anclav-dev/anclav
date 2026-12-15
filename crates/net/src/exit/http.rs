//! HTTP proxy client side: one `CONNECT host:port` per connection, optionally with
//! basic authentication. The proxy resolves the name.

use std::fmt::Write as _;

use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use zeroize::Zeroizing;

use super::{Auth, ExitError, ProxyAnswer, Target};
use crate::Why;

/// Longest response head we read before giving up on the proxy.
const HEAD_MAX: usize = 16 * 1024;
const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(BASE64[((n >> (18 - 6 * i)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn proxy(msg: impl Into<String>) -> ExitError {
    ExitError::Proxy(msg.into())
}

/// Opens a tunnel to `target`. The returned reader keeps any bytes the proxy sent
/// after its answer (a server that speaks first, like SSH, may already have).
pub async fn handshake<S: AsyncRead + AsyncWrite + Unpin>(
    mut s: S,
    target: &Target,
    auth: Option<&Auth>,
) -> Result<BufReader<S>, ExitError> {
    let authority = target.to_string();
    let mut req = Zeroizing::new(format!("CONNECT {authority} HTTP/1.1\r\nHost: {authority}\r\n"));
    if let Some(a) = auth {
        let creds = Zeroizing::new(format!("{}:{}", a.user, a.password));
        let token = Zeroizing::new(base64(creds.as_bytes()));
        let _ = write!(&mut *req, "Proxy-Authorization: Basic {}\r\n", token.as_str());
    }
    req.push_str("\r\n");
    s.write_all(req.as_bytes()).await?;
    s.flush().await?;
    drop(req);

    let mut r = BufReader::new(s);
    // Never more than HEAD_MAX in all, however long a line the proxy sends.
    let mut left = HEAD_MAX as u64;
    let mut next_line = async |r: &mut BufReader<S>| -> Result<Vec<u8>, ExitError> {
        let mut line = Vec::new();
        let n = (&mut *r).take(left).read_until(b'\n', &mut line).await?;
        left -= n as u64;
        if n == 0 || !line.ends_with(b"\n") {
            return Err(proxy("malformed answer"));
        }
        Ok(line)
    };
    let status = next_line(&mut r).await?;
    loop {
        let line = next_line(&mut r).await?;
        if line == b"\r\n" || line == b"\n" {
            break;
        }
    }
    let status = String::from_utf8_lossy(&status);
    let code: u16 = status
        .split_whitespace()
        .nth(1)
        .and_then(|c| c.parse().ok())
        .filter(|_| status.starts_with("HTTP/1."))
        .ok_or_else(|| proxy("not an HTTP proxy"))?;
    match code {
        200..=299 => Ok(r),
        407 if auth.is_some() => Err(ExitError::down(Why::ProxyLoginRefused)),
        407 => Err(ExitError::down(Why::ProxyWantsLogin)),
        other => Err(ExitError::Answered(ProxyAnswer::Http(other))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exit::Host;
    use tokio::io::{AsyncReadExt, DuplexStream, duplex};

    /// An HTTP proxy for one connection: answers `status` and returns the request head.
    async fn serve_one(s: DuplexStream, status: &str) -> String {
        let mut r = BufReader::new(s);
        let mut head = String::new();
        loop {
            let mut line = String::new();
            r.read_line(&mut line).await.unwrap();
            head.push_str(&line);
            if line == "\r\n" {
                break;
            }
        }
        let answer = format!("HTTP/1.1 {status}\r\nVia: test\r\n\r\nSSH-2.0-banner");
        r.get_mut().write_all(answer.as_bytes()).await.unwrap();
        head
    }

    fn target() -> Target {
        Target {
            host: Host::Name("example.com".into()),
            port: 443,
        }
    }

    #[test]
    fn basic_auth_is_standard_base64() {
        assert_eq!(base64(b"Aladdin:open sesame"), "QWxhZGRpbjpvcGVuIHNlc2FtZQ==");
        assert_eq!(base64(b"ab"), "YWI=");
        assert_eq!(base64(b""), "");
    }

    #[tokio::test]
    async fn connect_names_the_host_and_keeps_early_bytes() {
        let (client, server) = duplex(4096);
        let server = tokio::spawn(serve_one(server, "200 Connection established"));
        let auth = Auth {
            user: "Aladdin".into(),
            password: "open sesame".into(),
        };
        let mut s = handshake(client, &target(), Some(&auth)).await.unwrap();
        let head = server.await.unwrap();
        assert!(head.starts_with("CONNECT example.com:443 HTTP/1.1\r\n"), "{head}");
        assert!(head.contains("Proxy-Authorization: Basic QWxhZGRpbjpvcGVuIHNlc2FtZQ==\r\n"));
        let mut banner = [0u8; 14];
        s.read_exact(&mut banner).await.unwrap();
        assert_eq!(&banner, b"SSH-2.0-banner");
    }

    #[tokio::test]
    async fn refusals_are_errors_without_secrets() {
        let (client, server) = duplex(4096);
        tokio::spawn(serve_one(server, "407 Proxy Authentication Required"));
        let auth = Auth {
            user: "u".into(),
            password: "s3cret".into(),
        };
        let err = handshake(client, &target(), Some(&auth))
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("refused the user name"), "{err}");
        assert!(!err.contains("s3cret"));

        let (client, server) = duplex(4096);
        tokio::spawn(serve_one(server, "403 Forbidden"));
        let err = handshake(client, &target(), None).await.unwrap_err();
        assert_eq!(err.to_string(), "proxy: the proxy answered 403");
    }

    #[tokio::test]
    async fn an_endless_answer_is_cut_off() {
        let (client, mut server) = duplex(64 * 1024);
        tokio::spawn(async move {
            let _ = server.write_all(&vec![b'x'; 40 * 1024]).await;
        });
        let err = handshake(client, &target(), None).await.unwrap_err();
        assert_eq!(err.to_string(), "proxy: malformed answer");
    }
}
