//! Bounded in-RAM request journal and HTTP/1.1 helpers for host-side
//! `vault_proxy` (`DirectHost` VPS, ADR 0032).

use std::collections::VecDeque;
use std::io::{self, BufRead, BufReader, Cursor, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::{SystemTime, UNIX_EPOCH};

use anclav_domain::{JournalBody, JournalEntry, JournalRow, Outcome, Usage};

const MAX_ROWS: usize = 256;
const MAX_CHUNKED_BODY: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestBody {
    None,
    Fixed(u64),
    Chunked,
}

#[derive(Debug, Default)]
pub struct ProxyJournal {
    next_id: u64,
    entries: VecDeque<JournalEntry>,
}

impl ProxyJournal {
    pub fn record(&mut self, meta: ProxyRequestMeta) {
        self.next_id = self.next_id.saturating_add(1);
        let id = self.next_id;
        let path = strip_query_secrets(&meta.path);
        let row = JournalRow {
            id,
            at_ms: meta.at_ms,
            duration_ms: meta.duration_ms,
            tool: meta.tool,
            provider: meta.provider,
            host: meta.host,
            method: meta.method,
            path,
            model: None,
            usage: Usage::default(),
            outcome: if meta.status.is_some() {
                Outcome::Done
            } else {
                Outcome::Broken
            },
            status: meta.status,
            stream: false,
            stop: None,
            note: None,
            sent: meta.sent,
            received: meta.received,
        };
        let entry = JournalEntry {
            row,
            request: JournalBody::default(),
            response: JournalBody::default(),
        };
        if self.entries.len() >= MAX_ROWS {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);
    }

    pub fn rows(&self, after: u64) -> Vec<JournalRow> {
        self.entries
            .iter()
            .filter(|e| e.row.id > after)
            .map(|e| e.row.clone())
            .collect()
    }

    pub fn entry(&self, id: u64) -> Option<JournalEntry> {
        self.entries.iter().find(|e| e.row.id == id).cloned()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

pub struct ProxyRequestMeta {
    pub at_ms: u64,
    pub duration_ms: u64,
    pub tool: String,
    pub provider: String,
    pub host: String,
    pub method: String,
    pub path: String,
    pub status: Option<u16>,
    pub sent: u64,
    pub received: u64,
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| u64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

pub fn parse_http_status(chunk: &[u8]) -> Option<u16> {
    let line_end = chunk.iter().position(|&b| b == b'\n').unwrap_or(chunk.len());
    let line = std::str::from_utf8(&chunk[..line_end]).ok()?;
    let mut parts = line.split_whitespace();
    if !parts.next()?.starts_with("HTTP/") {
        return None;
    }
    parts.next()?.parse::<u16>().ok()
}

pub fn tool_from_headers(headers: &[(String, String)]) -> String {
    for (k, v) in headers {
        if k.eq_ignore_ascii_case("user-agent") {
            let token = v.split_whitespace().next().unwrap_or("");
            let name = token.split('/').next().unwrap_or(token).trim();
            if !name.is_empty() {
                return name.chars().take(32).collect();
            }
        }
    }
    "direct-vps".to_owned()
}

pub fn forward_http<U: Read + Write>(
    upstream: &mut U,
    head: &[u8],
    leftover: &[u8],
    body: RequestBody,
    client: &mut UnixStream,
) -> io::Result<(u64, u64, Option<u16>)> {
    let mut sent = head.len() as u64;
    upstream.write_all(head)?;
    match body {
        RequestBody::None => {}
        RequestBody::Fixed(total) => {
            let take_left = usize::try_from(total.min(leftover.len() as u64)).unwrap_or(leftover.len());
            if take_left > 0 {
                upstream.write_all(&leftover[..take_left])?;
                sent = sent.saturating_add(take_left as u64);
            }
            let remaining = total.saturating_sub(take_left as u64);
            if remaining > 0 {
                let mut limited = (&mut *client).take(remaining);
                let n = io::copy(&mut limited, upstream)?;
                sent = sent.saturating_add(n);
            }
        }
        RequestBody::Chunked => {
            let n = forward_chunked_body(leftover, client, upstream)?;
            sent = sent.saturating_add(n);
        }
    }
    upstream.flush()?;
    let mut buf = [0u8; 8192];
    let mut received = 0u64;
    let mut status = None;
    loop {
        let n = match upstream.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        if status.is_none() {
            status = parse_http_status(&buf[..n]);
        }
        received = received.saturating_add(n as u64);
        if client.write_all(&buf[..n]).is_err() {
            break;
        }
    }
    let _ = client.flush();
    Ok((sent, received, status))
}

fn forward_chunked_body<U: Write>(
    leftover: &[u8],
    client: &mut UnixStream,
    upstream: &mut U,
) -> io::Result<u64> {
    let mut reader = BufReader::new(Cursor::new(leftover).chain(client));
    let mut total = 0u64;
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "truncated chunked body",
            ));
        }
        upstream.write_all(line.as_bytes())?;
        total = total.saturating_add(n as u64);
        let size_hex = line
            .trim_end_matches(['\r', '\n'])
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        let size = u64::from_str_radix(size_hex, 16)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid chunk size"))?;
        if size == 0 {
            loop {
                line.clear();
                let tn = reader.read_line(&mut line)?;
                if tn == 0 {
                    break;
                }
                upstream.write_all(line.as_bytes())?;
                total = total.saturating_add(tn as u64);
                if line == "\r\n" || line == "\n" {
                    break;
                }
            }
            return Ok(total);
        }
        total = total.saturating_add(size);
        if total > MAX_CHUNKED_BODY {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "chunked body too large",
            ));
        }
        let mut chunk = (&mut reader).take(size);
        let copied = io::copy(&mut chunk, upstream)?;
        if copied != size {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "truncated chunk payload",
            ));
        }
        let mut crlf = [0u8; 2];
        reader.read_exact(&mut crlf)?;
        upstream.write_all(&crlf)?;
        total = total.saturating_add(2);
    }
}

pub fn classify_body(headers: &[(String, String)]) -> Result<RequestBody, (u16, &'static str)> {
    let mut te_values = Vec::new();
    for (k, v) in headers {
        if k.eq_ignore_ascii_case("transfer-encoding") {
            te_values.push(v.as_str());
        }
    }
    if !te_values.is_empty() {
        let joined = te_values.join(",");
        let codings: Vec<String> = joined
            .split(',')
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        if codings.as_slice() == ["chunked"] {
            return Ok(RequestBody::Chunked);
        }
        return Err((501, "unsupported transfer-encoding"));
    }
    if let Some(len) = content_length(headers) {
        return Ok(RequestBody::Fixed(len));
    }
    Ok(RequestBody::None)
}

pub fn authorize(headers: &[(String, String)], expected: &str) -> bool {
    for (k, v) in headers {
        let lower = k.to_ascii_lowercase();
        let candidate = if lower == "x-api-key" {
            Some(v.as_str())
        } else if lower == "authorization" {
            v.strip_prefix("Bearer ").or_else(|| v.strip_prefix("bearer "))
        } else {
            None
        };
        if let Some(tok) = candidate
            && constant_time_eq(tok.as_bytes(), expected.as_bytes())
        {
            return true;
        }
    }
    false
}

pub fn content_length(headers: &[(String, String)]) -> Option<u64> {
    headers.iter().find_map(|(k, v)| {
        k.eq_ignore_ascii_case("content-length")
            .then(|| v.parse::<u64>().ok())
            .flatten()
    })
}

pub fn write_status(w: &mut impl Write, code: u16, reason: &str, body: &[u8]) -> io::Result<()> {
    write!(
        w,
        "HTTP/1.1 {code} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    w.write_all(body)?;
    w.flush()
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b) {
        diff |= x ^ y;
    }
    diff == 0
}

fn strip_query_secrets(path: &str) -> String {
    match path.split_once('?') {
        Some((base, _)) => format!("{base}?<redacted>"),
        None => path.to_owned(),
    }
}
