//! Starting, ending and renewing a machine's server links (ADR 0034, 0035)
//! from the app or the command line. A link is `anclav server-link`: a process
//! of its own that lives as long as the machine, not as its starter, and holds
//! only the secrets handed to it on its stdin at the start (the server's, and
//! those of the server it goes through) — it never reads the secret store.
//! When a server's way changes, the links that reach it are made anew with the
//! new way's secrets; the old ones end, and every connection they carried with
//! them.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use anclav_app::{ServerStore, ServerVault};
use anclav_domain::{Server, ServerId, ServerSecrets};
use anclav_vmm_protocol::server_link::{LinkRole, link_args, machine_runs, stop_link};
use zeroize::Zeroizing;

use crate::Result;
use crate::entry_files::{ensure_private_dir, write_private_file};

/// How long a starter waits for a new link's socket.
const READY: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(50);

/// The file naming the server a link reaches, beside its PID file.
fn server_file(role: LinkRole) -> String {
    format!("{}-link.server", role.as_str())
}

/// What a link needs of the secret store: `server`'s secrets, and those of the
/// server it goes through.
pub(crate) fn link_secrets(
    servers: &dyn ServerStore,
    vault: &dyn ServerVault,
    server: &Server,
) -> Result<BTreeMap<String, ServerSecrets>> {
    let mut given = BTreeMap::new();
    given.insert(server.id.as_str().to_owned(), vault.get(&server.id)?);
    if let Some(via) = &server.via {
        if !servers.list()?.iter().any(|s| &s.id == via) {
            return Err("the server this one goes through is not kept any more".into());
        }
        given.insert(via.as_str().to_owned(), vault.get(via)?);
    }
    Ok(given)
}

/// Builds `anclav server-link` args carrying explicit `--starter <pid>` right
/// after the subcommand so `vmm-protocol`'s `is_link_args` matcher stays valid.
fn link_command_args(run_dir: &Path, server: &str, role: LinkRole, starter: u32) -> Vec<std::ffi::OsString> {
    let mut args = link_args(run_dir, server, role);
    args.splice(1..1, ["--starter".into(), starter.to_string().into()]);
    args
}

/// Starts `run_dir`'s link for `role` to `server` (ending the one before) and
/// waits for its socket; `pipe` is this app's `anclav`.
pub(crate) fn start_link(
    pipe: &Path,
    run_dir: &Path,
    server: &ServerId,
    role: LinkRole,
    secrets: &BTreeMap<String, ServerSecrets>,
) -> Result<()> {
    stop_link(run_dir, role);
    ensure_private_dir(run_dir)?;
    let log = run_dir.join(role.log_file());
    let _ = fs::remove_file(&log);
    let log_file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&log)?;
    let mut child = Command::new(pipe)
        .args(link_command_args(
            run_dir,
            server.as_str(),
            role,
            std::process::id(),
        ))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(log_file)
        // Out of reach of its starter's Ctrl+C: it lives as long as the machine.
        .process_group(0)
        .spawn()?;
    let given = Zeroizing::new(serde_json::to_string(secrets)?);
    let sent = child
        .stdin
        .take()
        .ok_or("the server link has no input")
        .and_then(|mut input| {
            input
                .write_all(given.as_bytes())
                .map_err(|_| "the server link did not take its secrets")
        });
    if let Err(e) = sent {
        end(&mut child);
        return Err(e.into());
    }
    write_private_file(&run_dir.join(role.pid_file()), child.id().to_string().as_bytes())?;
    write_private_file(&run_dir.join(server_file(role)), server.as_str().as_bytes())?;
    wait_ready(child, &run_dir.join(role.socket()), &log)
}

fn end(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn wait_ready(mut child: Child, socket: &Path, log: &Path) -> Result<()> {
    let started = Instant::now();
    while started.elapsed() < READY {
        if socket.exists() {
            // It runs on by itself; reaped here while this process lives.
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            return Ok(());
        }
        if let Some(status) = child.try_wait()? {
            let said = fs::read_to_string(log).unwrap_or_default();
            let said = said.trim();
            return Err(if said.is_empty() {
                format!("the server link ended ({status})")
            } else {
                format!("the server link: {said}")
            }
            .into());
        }
        std::thread::sleep(POLL);
    }
    end(&mut child);
    Err("the server link did not come up in time".into())
}

/// Ends `run_dir`'s link for `role`, its server file too.
pub(crate) fn end_link(run_dir: &Path, role: LinkRole) {
    stop_link(run_dir, role);
    let _ = fs::remove_file(run_dir.join(server_file(role)));
}

/// The running links (run folder, role, server) whose server is `changed` or
/// goes through it, among the machines' run folders under `runs`.
pub(crate) fn links_reaching(
    runs: &Path,
    servers: &[Server],
    changed: &ServerId,
) -> Vec<(PathBuf, LinkRole, Server)> {
    let Ok(dirs) = fs::read_dir(runs) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for dir in dirs.flatten().map(|e| e.path()) {
        if !machine_runs(&dir) {
            continue;
        }
        for role in [LinkRole::Exit, LinkRole::Entry] {
            let Ok(id) = fs::read_to_string(dir.join(server_file(role))) else {
                continue;
            };
            let Some(server) = servers.iter().find(|s| s.id.as_str() == id.trim()) else {
                // Its server is gone: the link ends, the machine goes nowhere.
                end_link(&dir, role);
                continue;
            };
            if &server.id == changed || server.via.as_ref() == Some(changed) {
                found.push((dir.clone(), role, server.clone()));
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_command_args_places_starter_before_run_and_keeps_role_last() {
        let args: Vec<String> = link_command_args(Path::new("/tmp/r"), "00", LinkRole::Exit, 4242)
            .into_iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args,
            [
                "server-link",
                "--starter",
                "4242",
                "--run",
                "/tmp/r",
                "--server",
                "00",
                "--role",
                "exit"
            ]
        );
    }
}
