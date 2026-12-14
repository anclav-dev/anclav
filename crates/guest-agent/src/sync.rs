//! The projects' sync server. The agent (root) only accepts streams on the sync port;
//! each is served by a child process of this same binary running as the profile's
//! user, so every file it makes is theirs and nothing runs with more rights.

use std::os::fd::AsFd;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

use crate::system::account;
use vsock::{VMADDR_CID_ANY, VsockListener};

/// The argument that makes this binary a sync server on stdin/stdout.
pub const SERVE_ARG: &str = "sync";

/// Starts accepting sync streams on a thread; returns once it listens.
pub fn listen(user: &str) -> Result<()> {
    let (uid, gid, home) = account(user)?;
    if uid == 0 {
        bail!("the sync never runs as root");
    }
    let listener = VsockListener::bind_with_cid_port(VMADDR_CID_ANY, anclav_sync::SYNC_PORT)
        .context("listen for the sync")?;
    let exe = std::env::current_exe().context("find the agent's binary")?;
    std::thread::Builder::new().name("sync".into()).spawn(move || {
        for stream in listener.incoming().flatten() {
            let fds = (
                stream.as_fd().try_clone_to_owned(),
                stream.as_fd().try_clone_to_owned(),
            );
            let (Ok(input), Ok(output)) = fds else { continue };
            let child = Command::new(&exe)
                .arg(SERVE_ARG)
                .env_clear()
                .env("HOME", &home)
                .env("PATH", "/usr/bin:/bin")
                .current_dir(&home)
                .uid(uid)
                .gid(gid)
                .stdin(Stdio::from(input))
                .stdout(Stdio::from(output))
                .stderr(Stdio::null())
                .spawn();
            match child {
                // Reaped on its own thread, so finished servers leave no zombies.
                Ok(mut c) => {
                    let _ = std::thread::Builder::new()
                        .name("sync-reap".into())
                        .spawn(move || c.wait());
                }
                Err(e) => eprintln!("guest-agent: sync server: {e}"),
            }
        }
    })?;
    Ok(())
}

/// The child's side: serves one stream on stdin/stdout, in the user's home.
pub fn serve() -> Result<()> {
    let home = std::env::var_os("HOME").map(PathBuf::from).context("no HOME")?;
    anclav_sync::serve_with_ready(std::io::stdin(), std::io::stdout(), &home, |dir| {
        if let Err(e) = crate::workspace_trust::trust_synced_dir(&home, dir) {
            eprintln!("guest-agent: workspace trust: {e:#}");
        }
    })?;
    Ok(())
}
