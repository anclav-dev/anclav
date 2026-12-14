//! `anclav console <id>`: attach read-only to a running local VM's debug console
//! Unix socket (`<run_dir>/console.sock`). Strictly compiled in debug builds only
//! (gated at `mod console_cmd` in `main.rs`).

use std::fs;
use std::io;
use std::net::Shutdown;
use std::os::unix::net::UnixStream;

use anclav_domain::ProfileId;
use anclav_vmm_protocol::DEBUG_CONSOLE_SOCKET;
use anyhow::{Context, Result, bail};

use crate::ctx::Ctx;

/// Streams the running local VM's debug console socket to stdout until EOF.
pub(crate) fn run(ctx: &Ctx, id: &ProfileId) -> Result<()> {
    let profile = ctx.profile_service().get(id)?;
    if !profile.location.is_local() {
        bail!("debug console socket is only available for local profiles");
    }
    let sock = ctx.layout.run(id).join(DEBUG_CONSOLE_SOCKET);
    let meta = fs::symlink_metadata(&sock).with_context(|| {
        format!(
            "debug console socket {} not found (is profile {id} running in a debug build?)",
            sock.display()
        )
    })?;
    if meta.file_type().is_symlink() {
        bail!("refusing symlink at {}", sock.display());
    }
    let mut stream = UnixStream::connect(&sock).with_context(|| format!("connect to {}", sock.display()))?;
    let _ = stream.shutdown(Shutdown::Write);
    let mut stdout = io::stdout().lock();
    io::copy(&mut stream, &mut stdout).context("stream debug console output")?;
    Ok(())
}
