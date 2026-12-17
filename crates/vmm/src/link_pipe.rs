//! `anclav-vmm --link-pipe <socket>`: the SSH exit `ssh`'s `ProxyCommand` (ADR
//! 0034). A pipe between `ssh` (stdin, stdout) and the machine's server link
//! socket, which reaches the server the way it is kept. Only a link socket is
//! accepted; when the link is not there, the connection fails: nothing else
//! is tried.

use std::io::{Read, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

use anclav_vmm_protocol::server_link::EXIT_LINK_SOCKET;
use anyhow::{Context, Result, bail};

pub(crate) fn run(mut args: impl Iterator<Item = std::ffi::OsString>) -> Result<()> {
    let socket = PathBuf::from(args.next().context("usage: anclav-vmm --link-pipe <socket>")?);
    if socket.file_name().is_none_or(|n| n != EXIT_LINK_SOCKET) {
        bail!("not a server link socket: {}", socket.display());
    }
    let link = UnixStream::connect(&socket)
        .with_context(|| format!("reach the server link at {}", socket.display()))?;
    let mut to_link = link.try_clone()?;
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut std::io::stdin().lock(), &mut to_link);
        let _ = to_link.shutdown(Shutdown::Write);
    });
    let mut from_link = link;
    let mut out = std::io::stdout().lock();
    let mut buf = [0u8; 16 * 1024];
    loop {
        let n = from_link.read(&mut buf)?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])?;
        out.flush()?;
    }
    // The link closed (the server's way changed, or it ended): the pipe ends
    // now, so ssh sees its connection gone; the stdin side is not waited for.
    Ok(())
}
