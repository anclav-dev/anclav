//! One ssh connection from the host, relayed to sshd on loopback so a session
//! sees a local client (`SSH_CLIENT` 127.0.0.1), as behind a cloud's session
//! tunnel. systemd accepts the connection on vsock port 22 and starts this per
//! connection with it on stdin (`sshd-vsock@.service`).
//!
//! The loopback leg sends at once (`TCP_NODELAY`): ssh writes small packets in
//! a row, and with Nagle each one after the first waited for sshd's delayed
//! acknowledgement, ~32 ms per command (`systemd-socket-proxyd` has no switch
//! for it).

use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::os::fd::AsFd;

use anyhow::{Context, Result};
use vsock::VsockStream;

/// The argument that makes this binary relay the connection on its stdin.
pub const RELAY_ARG: &str = "ssh-relay";

const SSHD: (&str, u16) = ("127.0.0.1", 22);
/// Large enough that a bulk copy (scp, a big output) takes few system calls.
const CHUNK: usize = 64 * 1024;

pub fn serve() -> Result<()> {
    let fd = std::io::stdin()
        .as_fd()
        .try_clone_to_owned()
        .context("take the connection")?;
    let host = VsockStream::from(fd);
    let sshd = TcpStream::connect(SSHD).context("connect to sshd")?;
    sshd.set_nodelay(true).context("TCP_NODELAY")?;
    let (to_sshd, from_host) = (sshd.try_clone()?, host.try_clone()?);
    std::thread::spawn(move || {
        pump(from_host, &to_sshd);
        let _ = to_sshd.shutdown(Shutdown::Write);
    });
    // Done when sshd is: whatever the host still sends has no one to read it.
    pump(sshd, &host);
    let _ = host.shutdown(Shutdown::Write);
    Ok(())
}

/// Copies until the end of `from` or the first error (either side gone).
fn pump(mut from: impl Read, mut to: impl Write) {
    let mut buf = vec![0; CHUNK];
    loop {
        match from.read(&mut buf) {
            Ok(0) => return,
            Ok(n) => {
                if to.write_all(&buf[..n]).is_err() {
                    return;
                }
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}
