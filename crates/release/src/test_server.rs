//! A small HTTP/1.1 server on loopback for the tests: serves files by path,
//! answers `Range: bytes=N-` with 206 (unless told not to), can cut a file's
//! first answer short, can refuse every range (416) or redirect a path, and
//! remembers the ranges asked.
#![allow(
    clippy::unwrap_used,
    clippy::missing_panics_doc,
    reason = "a test helper: a failure to bind loopback ends the test"
)]

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

#[derive(Debug, Default)]
pub struct Served {
    pub files: HashMap<String, Vec<u8>>,
    /// Send only this many bytes of the next full answer for this path, then close.
    pub cut_after: Option<(String, usize)>,
    /// Answer ranges with the whole file (a server without them).
    pub no_ranges: bool,
    /// Answer every ranged request with 416 (the range is not satisfiable).
    pub range_refused: bool,
    /// Answer these paths with a redirect to the address given.
    pub redirects: HashMap<String, String>,
    /// `(path, the range's start)` of each request, in order.
    pub asked: Vec<(String, Option<u64>)>,
}

#[derive(Debug, Clone)]
pub struct TestServer {
    pub base: String,
    pub served: Arc<Mutex<Served>>,
}

impl TestServer {
    pub fn start(files: &[(&str, &[u8])]) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let served = Arc::new(Mutex::new(Served {
            files: files.iter().map(|(p, b)| ((*p).to_owned(), b.to_vec())).collect(),
            ..Served::default()
        }));
        let shared = Arc::clone(&served);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = answer(stream, &shared);
            }
        });
        Self { base, served }
    }

    pub fn with<T>(&self, f: impl FnOnce(&mut Served) -> T) -> T {
        f(&mut self.served.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

fn answer(stream: TcpStream, served: &Mutex<Served>) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let path = line
        .split(' ')
        .nth(1)
        .unwrap_or("/")
        .trim_start_matches('/')
        .to_owned();
    let mut start = None;
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h)? == 0 || h == "\r\n" {
            break;
        }
        let lower = h.to_ascii_lowercase();
        if let Some(v) = lower.strip_prefix("range: bytes=") {
            start = v.trim().trim_end_matches('-').parse::<u64>().ok();
        }
    }
    let mut s = served.lock().unwrap_or_else(PoisonError::into_inner);
    s.asked.push((path.clone(), start));
    let mut out = stream;
    if let Some(to) = s.redirects.get(&path) {
        let head =
            format!("HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return out.write_all(head.as_bytes());
    }
    let Some(body) = s.files.get(&path).cloned() else {
        return out.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    };
    if start.is_some() && s.range_refused {
        return out.write_all(
            format!(
                "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .as_bytes(),
        );
    }
    let len = body.len();
    let (head, from) = match start {
        Some(from) if !s.no_ranges && usize::try_from(from).is_ok_and(|f| f < len) => {
            let from = usize::try_from(from).unwrap_or(0);
            let head = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {from}-{}/{len}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                len - 1,
                len - from
            );
            (head, from)
        }
        _ => (
            format!("HTTP/1.1 200 OK\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n"),
            0,
        ),
    };
    let mut to = len;
    if from == 0
        && let Some((_, cut)) = s.cut_after.take_if(|(p, _)| *p == path)
    {
        to = cut.min(len);
    }
    drop(s);
    out.write_all(head.as_bytes())?;
    out.write_all(&body[from..to])?;
    out.flush()
}
