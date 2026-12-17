//! Small real proxies on the host loopback for the VM tests: they connect where the
//! guest asked (through the host's own network) and remember what was asked. And
//! the `name=value` lines a script in the machine prints, read as a map.
#![allow(dead_code, reason = "each test binary uses a part")]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// Requests a proxy has served, as "host:port".
#[derive(Clone, Default)]
pub struct Seen(Arc<Mutex<Vec<String>>>);

impl Seen {
    fn push(&self, s: String) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).push(s);
    }
    pub fn all(&self) -> Vec<String> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

pub struct Proxy {
    pub port: u16,
    pub seen: Seen,
}

fn pipe(a: TcpStream, b: TcpStream) {
    let (mut a2, mut b2) = (a.try_clone().unwrap(), b.try_clone().unwrap());
    let up = std::thread::spawn(move || {
        let (mut a, mut b) = (a, b);
        let _ = std::io::copy(&mut a, &mut b);
        let _ = b.shutdown(Shutdown::Write);
    });
    let _ = std::io::copy(&mut b2, &mut a2);
    let _ = a2.shutdown(Shutdown::Write);
    let _ = up.join();
}

fn serve(handle: impl Fn(TcpStream, &Seen) + Send + Sync + 'static) -> Proxy {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Seen::default();
    let s = seen.clone();
    let handle = Arc::new(handle);
    std::thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            let (s, h) = (s.clone(), Arc::clone(&handle));
            std::thread::spawn(move || h(conn, &s));
        }
    });
    Proxy { port, seen }
}

fn read_n(c: &mut TcpStream, n: usize) -> Vec<u8> {
    let mut b = vec![0u8; n];
    c.read_exact(&mut b).unwrap();
    b
}

/// SOCKS5 that insists on `user`/`password`.
pub fn socks5(user: &'static str, password: &'static str) -> Proxy {
    socks5_to(user, password, |host, port| TcpStream::connect((host, port)))
}

/// SOCKS5 that insists on `user`/`password` and reaches what was asked through
/// `dial`: a test can make every name lead to its own server.
pub fn socks5_to(
    user: &'static str,
    password: &'static str,
    dial: fn(&str, u16) -> std::io::Result<TcpStream>,
) -> Proxy {
    serve(move |mut c, seen| {
        let n = read_n(&mut c, 2)[1];
        let methods = read_n(&mut c, usize::from(n));
        if !methods.contains(&2) {
            let _ = c.write_all(&[5, 0xFF]);
            return;
        }
        c.write_all(&[5, 2]).unwrap();
        let ulen = read_n(&mut c, 2)[1];
        let u = read_n(&mut c, usize::from(ulen));
        let plen = read_n(&mut c, 1)[0];
        let p = read_n(&mut c, usize::from(plen));
        let ok = u == user.as_bytes() && p == password.as_bytes();
        c.write_all(&[1, u8::from(!ok)]).unwrap();
        if !ok {
            return;
        }
        let head = read_n(&mut c, 4);
        let host = match head[3] {
            3 => {
                let len = read_n(&mut c, 1)[0];
                String::from_utf8(read_n(&mut c, usize::from(len))).unwrap()
            }
            1 => {
                let a = read_n(&mut c, 4);
                format!("{}.{}.{}.{}", a[0], a[1], a[2], a[3])
            }
            _ => return,
        };
        let port = u16::from_be_bytes(read_n(&mut c, 2).try_into().unwrap());
        seen.push(format!("{host}:{port}"));
        match located(&host, port).map_or_else(|| dial(&host, port), |p| TcpStream::connect(("127.0.0.1", p)))
        {
            Ok(up) => {
                c.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).unwrap();
                pipe(c, up);
            }
            Err(_) => {
                let _ = c.write_all(&[5, 5, 0, 1, 0, 0, 0, 0, 0, 0]);
            }
        }
    })
}

/// HTTP CONNECT proxy that insists on basic auth with `token` (base64 of user:pass).
pub fn http_connect(token: &'static str) -> Proxy {
    serve(move |c, seen| {
        let mut r = BufReader::new(c.try_clone().unwrap());
        let mut request = String::new();
        r.read_line(&mut request).unwrap();
        let mut authorized = false;
        loop {
            let mut line = String::new();
            if r.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                break;
            }
            authorized |= line.trim() == format!("Proxy-Authorization: Basic {token}");
        }
        let mut c = c;
        if !authorized {
            let _ = c.write_all(b"HTTP/1.1 407 Proxy Authentication Required\r\nContent-Length: 0\r\n\r\n");
            return;
        }
        let target = request.split_whitespace().nth(1).unwrap_or_default().to_owned();
        seen.push(target.clone());
        let here = target
            .rsplit_once(':')
            .and_then(|(host, port)| located(host, port.parse().ok()?));
        match here.map_or_else(
            || TcpStream::connect(target.as_str()),
            |p| TcpStream::connect(("127.0.0.1", p)),
        ) {
            Ok(up) => {
                c.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
                    .unwrap();
                pipe(c, up);
            }
            Err(_) => {
                let _ = c.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n");
            }
        }
    })
}

/// The location services and public resolvers a machine's network asks through
/// its exit (`anclav_net::test_peer::world`), served on the host loopback: the
/// tests' proxies send them there (their own servers or the internet get the
/// rest), and `Anclav::new` has the test build trust its certificate (`pem`,
/// written to `test-locate-ca.pem`).
pub struct World {
    port: u16,
    pub pem: String,
}

pub fn world() -> &'static World {
    static WORLD: OnceLock<World> = OnceLock::new();
    WORLD.get_or_init(|| {
        let (port, pem) = anclav_net::test_peer::world::start().unwrap();
        World { port, pem }
    })
}

/// The port on this computer serving `host:port` when it is one of the world's.
fn located(host: &str, port: u16) -> Option<u16> {
    use anclav_net::test_peer::world::{ADDRESSES, NAMES};
    let ours = NAMES.contains(&host) || host.parse().is_ok_and(|ip| ADDRESSES.contains(&ip));
    (port == 443 && ours).then(|| world().port)
}

/// A web server on the host loopback: answers every GET with `page`, and keeps the
/// body of every POST.
pub struct Site {
    pub port: u16,
    pub posted: Seen,
}

pub fn site(page: &'static str) -> Site {
    let p = serve(move |c, posted| {
        let mut r = BufReader::new(c.try_clone().unwrap());
        let mut request = String::new();
        if r.read_line(&mut request).is_err() {
            return;
        }
        let mut length = 0;
        loop {
            let mut line = String::new();
            if r.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                break;
            }
            if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = v.trim().parse().unwrap_or(0);
            }
        }
        let mut body = vec![0u8; length];
        let _ = r.read_exact(&mut body);
        if request.starts_with("POST") {
            posted.push(String::from_utf8_lossy(&body).into_owned());
        }
        let answer = if request.starts_with("GET") { page } else { "" };
        let mut c = c;
        let _ = write!(
            c,
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
            answer.len()
        );
    });
    Site {
        port: p.port,
        posted: p.seen,
    }
}

/// `name=value` lines as a map (other lines are left out).
pub fn facts(text: &str) -> std::collections::BTreeMap<String, String> {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.to_owned(), v.trim().to_owned()))
        .collect()
}
