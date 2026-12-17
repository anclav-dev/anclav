//! The Direct VPS browser's only way out (W32-06): a SOCKS5 listener on a private
//! Unix socket in the profile's run folder (`0600`, the server user's alone).
//! Firefox is told to send every connection and every name there
//! (`direct_browser_x11::egress_prefs`); the listener resolves names itself and
//! connects only where `direct_egress_rules` allows, to the very address it
//! checked, so a name that changes its answer (rebinding) gains nothing.

use std::fs;
use std::io::{self, ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpStream, ToSocketAddrs};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result};

use crate::direct_egress_rules::{allowed, own_addresses};

/// The socket's name in the profile's run folder.
pub(crate) const EGRESS_SOCKET: &str = "browser-egress.sock";
const PRIVATE_SOCKET: u32 = 0o600;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const ACCEPT_IDLE: Duration = Duration::from_millis(25);
/// The most connections open at once; a browser keeps far fewer.
const MAX_OPEN: usize = 512;

const VERSION: u8 = 5;
const NO_AUTH: u8 = 0;
const NO_METHOD: u8 = 0xFF;
const CONNECT: u8 = 1;
const ATYP_V4: u8 = 1;
const ATYP_NAME: u8 = 3;
const ATYP_V6: u8 = 4;
const REPLY_OK: u8 = 0;
const REPLY_NOT_ALLOWED: u8 = 2;
const REPLY_HOST_UNREACHABLE: u8 = 4;
const REPLY_COMMAND: u8 = 7;
const REPLY_ADDRESS_TYPE: u8 = 8;

/// Serves the browser's way out at `<run_dir>/browser-egress.sock` until `stop`.
pub(crate) fn spawn(run_dir: &Path, stop: Arc<AtomicBool>) -> Result<PathBuf> {
    let path = run_dir.join(EGRESS_SOCKET);
    let _ = fs::remove_file(&path);
    let listener = UnixListener::bind(&path).context("bind the browser's way out")?;
    fs::set_permissions(&path, fs::Permissions::from_mode(PRIVATE_SOCKET))?;
    listener.set_nonblocking(true)?;
    let open = Arc::new(AtomicUsize::new(0));
    thread::Builder::new()
        .name("browser-egress".into())
        .spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((client, _)) => {
                        if open.load(Ordering::Relaxed) >= MAX_OPEN || client.set_nonblocking(false).is_err()
                        {
                            continue;
                        }
                        open.fetch_add(1, Ordering::Relaxed);
                        let done = Arc::clone(&open);
                        let served = thread::Builder::new().spawn(move || {
                            let _ = serve(client, &own_addresses());
                            done.fetch_sub(1, Ordering::Relaxed);
                        });
                        if served.is_err() {
                            // The thread never ran: give its place back.
                            open.fetch_sub(1, Ordering::Relaxed);
                        }
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => thread::sleep(ACCEPT_IDLE),
                    Err(_) => break,
                }
            }
        })
        .context("start the browser's way out")?;
    Ok(path)
}

/// Where the browser asked to go.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    Ip(IpAddr, u16),
    Name(String, u16),
}

/// One connection: the SOCKS5 greeting and `CONNECT`, the destination checked,
/// then bytes both ways until either side ends.
fn serve(mut client: UnixStream, own: &[IpAddr]) -> io::Result<()> {
    client.set_read_timeout(Some(HANDSHAKE_TIMEOUT))?;
    let asked = match handshake(&mut client)? {
        Ok(asked) => asked,
        Err(code) => return reply(&mut client, code),
    };
    let candidates = match &asked {
        Asked::Ip(ip, port) => vec![SocketAddr::new(*ip, *port)],
        Asked::Name(name, port) => match (name.as_str(), *port).to_socket_addrs() {
            Ok(found) => found.collect(),
            Err(_) => return reply(&mut client, REPLY_HOST_UNREACHABLE),
        },
    };
    // Every answer is checked: one that points inside refuses the name.
    if candidates.is_empty() || candidates.iter().any(|a| !allowed(a.ip(), own)) {
        return reply(&mut client, REPLY_NOT_ALLOWED);
    }
    let Some(upstream) = candidates
        .iter()
        .find_map(|a| TcpStream::connect_timeout(a, CONNECT_TIMEOUT).ok())
    else {
        return reply(&mut client, REPLY_HOST_UNREACHABLE);
    };
    reply(&mut client, REPLY_OK)?;
    client.set_read_timeout(None)?;
    let _ = upstream.set_nodelay(true);
    splice(client, upstream)
}

/// Reads the greeting and the request; `Err(code)` inside: refused with that reply.
fn handshake(client: &mut UnixStream) -> io::Result<Result<Asked, u8>> {
    let mut head = [0_u8; 2];
    client.read_exact(&mut head)?;
    let mut methods = vec![0_u8; usize::from(head[1])];
    client.read_exact(&mut methods)?;
    if head[0] != VERSION || !methods.contains(&NO_AUTH) {
        client.write_all(&[VERSION, NO_METHOD])?;
        return Err(io::Error::new(ErrorKind::InvalidData, "not a SOCKS5 client"));
    }
    client.write_all(&[VERSION, NO_AUTH])?;
    let mut req = [0_u8; 4];
    client.read_exact(&mut req)?;
    if req[0] != VERSION {
        return Err(io::Error::new(ErrorKind::InvalidData, "not a SOCKS5 request"));
    }
    if req[1] != CONNECT {
        return Ok(Err(REPLY_COMMAND));
    }
    let asked = match req[3] {
        ATYP_V4 => {
            let mut a = [0_u8; 4];
            client.read_exact(&mut a)?;
            Asked::Ip(IpAddr::V4(Ipv4Addr::from(a)), read_port(client)?)
        }
        ATYP_V6 => {
            let mut a = [0_u8; 16];
            client.read_exact(&mut a)?;
            Asked::Ip(IpAddr::V6(Ipv6Addr::from(a)), read_port(client)?)
        }
        ATYP_NAME => {
            let mut len = [0_u8; 1];
            client.read_exact(&mut len)?;
            let mut name = vec![0_u8; usize::from(len[0])];
            client.read_exact(&mut name)?;
            let port = read_port(client)?;
            match String::from_utf8(name) {
                Ok(name) if !name.is_empty() && name.bytes().all(|b| b.is_ascii_graphic()) => {
                    match name.parse::<IpAddr>() {
                        Ok(ip) => Asked::Ip(ip, port),
                        Err(_) => Asked::Name(name, port),
                    }
                }
                _ => return Ok(Err(REPLY_NOT_ALLOWED)),
            }
        }
        _ => return Ok(Err(REPLY_ADDRESS_TYPE)),
    };
    Ok(Ok(asked))
}

fn read_port(client: &mut UnixStream) -> io::Result<u16> {
    let mut p = [0_u8; 2];
    client.read_exact(&mut p)?;
    Ok(u16::from_be_bytes(p))
}

/// A reply with no bound address (the browser does not use it).
fn reply(client: &mut UnixStream, code: u8) -> io::Result<()> {
    client.write_all(&[VERSION, code, 0, ATYP_V4, 0, 0, 0, 0, 0, 0])
}

fn splice(client: UnixStream, upstream: TcpStream) -> io::Result<()> {
    let mut c_read = client.try_clone()?;
    let mut u_write = upstream.try_clone()?;
    let (mut u_read, mut c_write) = (upstream, client);
    let up = thread::spawn(move || {
        let _ = io::copy(&mut c_read, &mut u_write);
        let _ = u_write.shutdown(Shutdown::Write);
    });
    let _ = io::copy(&mut u_read, &mut c_write);
    let _ = c_write.shutdown(Shutdown::Both);
    let _ = up.join();
    Ok(())
}

#[cfg(test)]
#[path = "direct_egress_tests.rs"]
mod tests;
