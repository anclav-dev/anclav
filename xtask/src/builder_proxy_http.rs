//! Strict RFC 9112 HTTP/1.x request-head parsing and outbound request rewriting
//! for the builder proxy (pure `std`).

use std::fmt::Write as _;
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

use super::net::{ConnectError, parse_host_port, split_http_url};

pub(super) const MAX_HEADER_BYTES: usize = 64 * 1024;
const READ_CHUNK_BYTES: usize = 4096;
const HEADER_READ_TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_HTTP_PORT: u16 = 80;
const DEFAULT_CONNECT_PORT: u16 = 443;

pub(super) enum HeadRead {
    Eof,
    TooLarge,
    Parsed { head: Vec<u8>, rest: Vec<u8> },
}

pub(super) fn read_request_head(stream: &mut UnixStream) -> io::Result<HeadRead> {
    stream.set_read_timeout(Some(HEADER_READ_TIMEOUT))?;
    let mut buf = Vec::with_capacity(READ_CHUNK_BYTES);
    let mut tmp = [0u8; READ_CHUNK_BYTES];
    loop {
        let search_start = buf.len().saturating_sub(READ_CHUNK_BYTES + 3);
        if let Some(rel) = buf[search_start..].windows(4).position(|w| w == b"\r\n\r\n") {
            let end = search_start + rel + 4;
            if end > MAX_HEADER_BYTES {
                return Ok(HeadRead::TooLarge);
            }
            let rest = buf.split_off(end);
            return Ok(HeadRead::Parsed { head: buf, rest });
        }
        if buf.len() >= MAX_HEADER_BYTES {
            return Ok(HeadRead::TooLarge);
        }
        let max_read = tmp.len().min(MAX_HEADER_BYTES + 1 - buf.len());
        let n = stream.read(&mut tmp[..max_read])?;
        if n == 0 {
            return Ok(HeadRead::Eof);
        }
        buf.extend_from_slice(&tmp[..n]);
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum ParseError {
    BadRequest(&'static str),
    UnsupportedVersion,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BodyFraming {
    None,
    ContentLength(u64),
    Chunked,
}

#[derive(Debug)]
pub(super) enum ParsedRequest {
    Connect {
        host: String,
        port: u16,
    },
    Forward {
        host: String,
        port: u16,
        outbound_head: String,
        framing: BodyFraming,
    },
}

fn is_tchar(b: u8) -> bool {
    b.is_ascii_alphanumeric()
        || matches!(
            b,
            b'!' | b'#'
                | b'$'
                | b'%'
                | b'&'
                | b'\''
                | b'*'
                | b'+'
                | b'-'
                | b'.'
                | b'^'
                | b'_'
                | b'`'
                | b'|'
                | b'~'
        )
}

fn has_forbidden_ctl(s: &str) -> bool {
    s.bytes().any(|b| matches!(b, b'\r' | b'\n' | 0))
}

fn is_valid_token(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(is_tchar)
}

fn is_valid_request_target(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b > 0x20 && b < 0x7F)
}

fn parse_content_length(raw: &str) -> Result<u64, ParseError> {
    let trimmed = raw.trim_matches([' ', '\t']);
    if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ParseError::BadRequest("invalid Content-Length\n"));
    }
    trimmed
        .parse::<u64>()
        .map_err(|_| ParseError::BadRequest("invalid Content-Length\n"))
}

fn is_hop_by_hop(lower_name: &str) -> bool {
    lower_name.starts_with("proxy-")
        || matches!(
            lower_name,
            "connection" | "keep-alive" | "te" | "trailers" | "upgrade"
        )
}

pub(super) fn parse_request_head(head: &[u8]) -> Result<ParsedRequest, ParseError> {
    let text = std::str::from_utf8(head).map_err(|_| ParseError::BadRequest("invalid utf-8\n"))?;
    let body = text
        .strip_suffix("\r\n\r\n")
        .ok_or(ParseError::BadRequest("unterminated request headers\n"))?;
    let mut lines = body.split("\r\n");
    let req_line = lines
        .next()
        .filter(|l| !l.is_empty())
        .ok_or(ParseError::BadRequest("empty request\n"))?;
    if has_forbidden_ctl(req_line) {
        return Err(ParseError::BadRequest("illegal control char in request line\n"));
    }

    // Strict RFC 9112 request-line: SP-delimited method, target, HTTP-version.
    let mut parts = req_line.split(' ');
    let (Some(method), Some(target), Some(version), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(ParseError::BadRequest("malformed request line\n"));
    };
    if !is_valid_token(method) || !is_valid_request_target(target) {
        return Err(ParseError::BadRequest("invalid method or request target\n"));
    }
    if !matches!(version, "HTTP/1.0" | "HTTP/1.1") {
        if version.starts_with("HTTP/") {
            return Err(ParseError::UnsupportedVersion);
        }
        return Err(ParseError::BadRequest("invalid HTTP version\n"));
    }

    let mut headers = Vec::new();
    let mut has_te = false;
    let mut content_length: Option<u64> = None;

    for line in lines {
        if line.is_empty() || has_forbidden_ctl(line) {
            return Err(ParseError::BadRequest("illegal header line\n"));
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(ParseError::BadRequest("malformed header\n"));
        };
        if !is_valid_token(name) {
            return Err(ParseError::BadRequest("invalid header name\n"));
        }
        let lower = name.to_ascii_lowercase();
        if lower == "transfer-encoding" {
            has_te = true;
        } else if lower == "content-length" {
            let parsed = parse_content_length(value)?;
            if let Some(prev) = content_length
                && prev != parsed
            {
                return Err(ParseError::BadRequest("conflicting Content-Length\n"));
            }
            content_length = Some(parsed);
        }
        headers.push((lower, line));
    }

    if has_te && content_length.is_some() {
        return Err(ParseError::BadRequest(
            "both Transfer-Encoding and Content-Length present\n",
        ));
    }

    if method.eq_ignore_ascii_case("CONNECT") {
        let (host, port) = parse_host_port(target, DEFAULT_CONNECT_PORT)
            .ok_or(ParseError::BadRequest("invalid CONNECT target\n"))?;
        return Ok(ParsedRequest::Connect { host, port });
    }

    let (authority, path) =
        split_http_url(target).ok_or(ParseError::BadRequest("expected absolute http:// URI\n"))?;
    let (host, port) = parse_host_port(authority, DEFAULT_HTTP_PORT)
        .ok_or(ParseError::BadRequest("invalid target host\n"))?;

    let mut outbound_head = String::with_capacity(512);
    let _ = write!(outbound_head, "{method} {path} {version}\r\n");
    let mut has_host = false;
    for (lower, line) in headers {
        if is_hop_by_hop(&lower) {
            continue;
        }
        if lower == "host" {
            has_host = true;
        }
        outbound_head.push_str(line);
        outbound_head.push_str("\r\n");
    }
    if !has_host {
        let _ = write!(outbound_head, "Host: {authority}\r\n");
    }
    outbound_head.push_str("Connection: close\r\n\r\n");

    let framing = if has_te {
        BodyFraming::Chunked
    } else if let Some(len) = content_length.filter(|&n| n > 0) {
        BodyFraming::ContentLength(len)
    } else {
        BodyFraming::None
    };

    Ok(ParsedRequest::Forward {
        host,
        port,
        outbound_head,
        framing,
    })
}

pub(super) fn send_connect_error(client: &mut UnixStream, err: &ConnectError) {
    let _ = match err {
        ConnectError::Blocked => send_error(client, 403, "Forbidden", "blocked destination\n"),
        ConnectError::Timeout => send_error(client, 504, "Gateway Timeout", "upstream timed out\n"),
        ConnectError::Failed(msg) => {
            send_error(client, 502, "Bad Gateway", &format!("connect failed: {msg}\n"))
        }
    };
}

pub(super) fn send_error(client: &mut UnixStream, code: u16, reason: &str, body: &str) -> io::Result<()> {
    let resp = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    client.write_all(resp.as_bytes())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests fail on purpose")]

    use super::{BodyFraming, ParseError, ParsedRequest, parse_request_head};

    #[test]
    fn rejects_header_smuggling_and_malformed_requests() {
        let bad_cases: &[&[u8]] = &[
            // Bare LF header injection inside request line or header
            b"GET http://example.com/ HTTP/1.1\nHost: example.com\r\n\r\n",
            b"GET http://example.com/ HTTP/1.1\r\nX-A: 1\nX-B: 2\r\n\r\n",
            // Bare CR and NUL byte
            b"GET http://example.com/ HTTP/1.1\r\nX-A: 1\rX-B: 2\r\n\r\n",
            b"GET http://example.com/ HTTP/1.1\r\nX-A: a\0b\r\n\r\n",
            // Whitespace before colon
            b"POST http://example.com/ HTTP/1.1\r\nTransfer-Encoding : chunked\r\n\r\n",
            b"GET http://example.com/ HTTP/1.1\r\nHost : evil.com\r\n\r\n",
            // Header missing colon
            b"GET http://example.com/ HTTP/1.1\r\nBrokenHeader\r\n\r\n",
            // Tab or extra SP in request line
            b"GET\thttp://example.com/\tHTTP/1.1\r\nHost: example.com\r\n\r\n",
            b"GET  http://example.com/ HTTP/1.1\r\nHost: example.com\r\n\r\n",
            // Both Transfer-Encoding and Content-Length (TE+CL smuggling)
            b"POST http://example.com/ HTTP/1.1\r\nTransfer-Encoding: chunked\r\nContent-Length: 5\r\n\r\n",
            // Conflicting Content-Length headers
            b"POST http://example.com/ HTTP/1.1\r\nContent-Length: 5\r\nContent-Length: 10\r\n\r\n",
            // Non-numeric Content-Length
            b"POST http://example.com/ HTTP/1.1\r\nContent-Length: +5\r\n\r\n",
        ];
        for raw in bad_cases {
            let err = parse_request_head(raw).unwrap_err();
            assert!(
                matches!(err, ParseError::BadRequest(_)),
                "expected BadRequest for {raw:?}, got {err:?}"
            );
        }

        let err =
            parse_request_head(b"GET http://example.com/ HTTP/2.0\r\nHost: example.com\r\n\r\n").unwrap_err();
        assert_eq!(err, ParseError::UnsupportedVersion);
    }

    #[test]
    fn distinguishes_body_framing_modes() {
        assert!(matches!(
            parse_request_head(b"GET http://example.com/ HTTP/1.1\r\nHost: example.com\r\n\r\n").unwrap(),
            ParsedRequest::Forward {
                framing: BodyFraming::None,
                ..
            }
        ));
        assert!(matches!(
            parse_request_head(b"POST http://example.com/ HTTP/1.1\r\nContent-Length: 0\r\n\r\n").unwrap(),
            ParsedRequest::Forward {
                framing: BodyFraming::None,
                ..
            }
        ));
        assert!(matches!(
            parse_request_head(b"POST http://example.com/ HTTP/1.1\r\nContent-Length: 42\r\n\r\n").unwrap(),
            ParsedRequest::Forward {
                framing: BodyFraming::ContentLength(42),
                ..
            }
        ));
        assert!(matches!(
            parse_request_head(b"POST http://example.com/ HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n")
                .unwrap(),
            ParsedRequest::Forward {
                framing: BodyFraming::Chunked,
                ..
            }
        ));
    }
}
