//! Named SSH `-R` reverse Unix-socket forwards with socket rotation and
//! atomic `<name>.path` publication (ADR 0032, ADR 0038).
//!
//! A single server profile can hold multiple independent reverse forwards in the
//! same `remote_run` folder (e.g., `"api-proxy"` for Direct VPS API keys and
//! `"host-build"` for Computer Tools), keyed by `(remote_run, name)`.

use std::path::{Path, PathBuf};
use std::sync::PoisonError;
use std::time::Duration;

use anclav_domain::Server;

use crate::command::{Call, plain_remote, remote};
use crate::master::{MUX_CHECK_TIMEOUT, MUX_FORWARD_TIMEOUT, is_mux_error, run_bounded};
use crate::{Result, SshRemote, run_dir};

/// A named reverse Unix-socket forward (`ssh -R <remote_run>/<name>-<gen>.sock:<local>`)
/// that rotates its remote socket filename on every reconnect so `StreamLocalBindUnlink no`
/// on Ubuntu/Debian VPSs never causes bind failures after host sleep/wake (ADR 0032, ADR 0038).
#[derive(Debug, Clone)]
pub struct ReverseForward {
    pub name: String,
    pub local: PathBuf,
    pub remote_run: String,
    pub active_remote: Option<String>,
    pub active_local: Option<PathBuf>,
    pub forwarded_on: u64,
    pub sock_gen: u64,
}

/// Default reverse-forward name for Direct VPS vault proxy (ADR 0032).
pub(crate) const API_PROXY_NAME: &str = "api-proxy";
/// Reverse-forward name for the host-side Computer Tools bridge (ADR 0038).
pub(crate) const HOST_BUILD_NAME: &str = "host-build";
const MAX_REVERSE_NAME_LEN: usize = 32;

/// Validates that a reverse-forward name contains only plain lowercase ASCII `[a-z0-9-]`.
pub(crate) fn valid_reverse_name(name: &str) -> Result<()> {
    let valid = !name.is_empty()
        && name.len() <= MAX_REVERSE_NAME_LEN
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'));
    if valid {
        Ok(())
    } else {
        Err(format!("invalid reverse forward name: {name:?}").into())
    }
}

impl SshRemote {
    /// Registers a named reverse Unix-socket forward (`<remote_run>/<name>-<gen>.sock`
    /// published via `<remote_run>/<name>.path`) with automatic socket rotation and
    /// sleep/wake recovery.
    pub fn forward_reverse_named(
        &self,
        server: &Server,
        local: &Path,
        remote_run: &str,
        name: &str,
    ) -> Result<()> {
        plain_remote(remote_run)?;
        valid_reverse_name(name)?;
        run_dir::check_socket_path(local)?;
        let gate = self.gate(&server.id);
        let _guard = gate.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(open) = self.lock().get_mut(&server.id) {
            open.link
                .want_reverse_named(local.to_owned(), remote_run.to_owned(), name.to_owned());
        }
        self.master_locked(server)
    }

    /// Cancels and forgets the named reverse forward `(remote_run, name)` on `server`
    /// (best effort).
    pub fn unforward_reverse_named(&self, server: &Server, remote_run: &str, name: &str) {
        self.teardown_reverse_named(server, remote_run, name, true);
    }

    /// Forgets a stale named reverse forward `(remote_run, name)` on `server`,
    /// cancelling only this process's `-R` tunnel without removing remote
    /// `<name>-*.sock` or `<name>.path` files that may belong to another live run.
    pub fn forget_stale_reverse_named(&self, server: &Server, remote_run: &str, name: &str) {
        self.teardown_reverse_named(server, remote_run, name, false);
    }

    fn teardown_reverse_named(
        &self,
        server: &Server,
        remote_run: &str,
        name: &str,
        remove_remote_files: bool,
    ) {
        if plain_remote(remote_run).is_err() || valid_reverse_name(name).is_err() {
            return;
        }
        let gate = self.gate(&server.id);
        let _guard = gate.lock().unwrap_or_else(PoisonError::into_inner);
        let removed = self
            .lock()
            .get_mut(&server.id)
            .and_then(|open| open.link.forget_reverse_named(remote_run, name));
        let Some(rev) = removed else {
            return;
        };
        let alive = self.check_master(server).0;
        if remove_remote_files {
            self.cancel_reverse_forward(server, &rev, alive);
        } else {
            self.cancel_reverse_tunnel(server, &rev, alive);
        }
    }

    /// Forgets stale reverse forwards whose local socket lives under `path`,
    /// cancelling only their `-R` tunnels without deleting remote files.
    pub fn forget_stale_reverse_under(&self, server: &Server, path: &Path) {
        let gate = self.gate(&server.id);
        let _guard = gate.lock().unwrap_or_else(PoisonError::into_inner);
        let removed = self
            .lock()
            .get_mut(&server.id)
            .map(|open| open.link.forget_reverse_under(path))
            .unwrap_or_default();
        if removed.is_empty() {
            return;
        }
        let alive = self.check_master(server).0;
        for rev in &removed {
            self.cancel_reverse_tunnel(server, rev, alive);
        }
    }

    /// Applies every pending reverse forward on `server` (caller holds `gate`).
    pub(crate) fn apply_reverse_forwards_locked(
        &self,
        server: &Server,
        pending: Vec<ReverseForward>,
    ) -> Result<()> {
        for rev in pending {
            valid_reverse_name(&rev.name)?;
            if let Some(active) = &rev.active_remote {
                let prev_local = rev.active_local.as_ref().unwrap_or(&rev.local);
                let spec = format!("{active}:{}", prev_local.display());
                let call = self.call(server, &["-O", "cancel", "-R", &spec]);
                let mut cmd = call.command();
                let _ = run_bounded(&mut cmd, MUX_CHECK_TIMEOUT);
            }
            let next_gen = rev.sock_gen.saturating_add(1);
            let remote_sock = format!("{}/{}-{next_gen}.sock", rev.remote_run, rev.name);
            let path_file = format!("{}/{}.path", rev.remote_run, rev.name);
            // Unlink stale sockets first so Ubuntu/Debian `StreamLocalBindUnlink no`
            // never rejects `-O forward -R` after host sleep or Wi-Fi drop.
            let clean = format!("rm -f '{}/{}-'*.sock", rev.remote_run, rev.name);
            let clean_call = self.call(server, &[]);
            let mut clean_cmd = clean_call.command();
            clean_cmd.arg(remote(&clean));
            let _ = run_bounded(&mut clean_cmd, MUX_FORWARD_TIMEOUT);
            let spec = format!("{remote_sock}:{}", rev.local.display());
            let fwd_call = self.call(server, &["-O", "forward", "-R", &spec]);
            let mut fwd_cmd = fwd_call.command();
            let out = run_bounded(&mut fwd_cmd, MUX_FORWARD_TIMEOUT)
                .map_err(|e| self.fail_mux(server, format!("reverse forward: {e}")))?;
            if !out.status.success() {
                let said = String::from_utf8_lossy(&out.stderr).trim().to_owned();
                let msg = format!("reverse forward: {said}");
                if is_mux_error(&said) || !self.check_master(server).0 {
                    return Err(self.fail_mux(server, msg));
                }
                return Err(msg.into());
            }
            let publish = format!(
                "sh -c 'umask 077; printf \"%s\\n\" \"{remote_sock}\" > \"{path_file}.tmp\" && mv -f \"{path_file}.tmp\" \"{path_file}\"'"
            );
            let pub_call = self.call(server, &[]);
            let mut pub_cmd = pub_call.command();
            pub_cmd.arg(remote(&publish));
            let pub_out = run_bounded(&mut pub_cmd, MUX_FORWARD_TIMEOUT)
                .map_err(|e| self.fail_mux(server, format!("publish {}.path: {e}", rev.name)))?;
            if !pub_out.status.success() {
                let said = String::from_utf8_lossy(&pub_out.stderr).trim().to_owned();
                let msg = format!("publish {}.path: {said}", rev.name);
                if is_mux_error(&said) || !self.check_master(server).0 {
                    return Err(self.fail_mux(server, msg));
                }
                return Err(msg.into());
            }
            if let Some(open) = self.lock().get_mut(&server.id) {
                open.link.set_reverse(
                    &rev.remote_run,
                    &rev.name,
                    remote_sock,
                    rev.local.clone(),
                    next_gen,
                );
            }
        }
        Ok(())
    }

    /// Builds the SSH commands for tearing down a reverse forward. When
    /// `remove_remote_files` is false (stale run teardown), only `-O cancel -R`
    /// scoped to the dead local socket is built so another process's live
    /// remote sockets and `.path` file are never wiped.
    fn reverse_teardown_calls(
        &self,
        server: &Server,
        rev: &ReverseForward,
        remove_remote_files: bool,
    ) -> Vec<(Call, Duration)> {
        let mut calls = Vec::new();
        if let Some(active) = &rev.active_remote {
            let prev_local = rev.active_local.as_ref().unwrap_or(&rev.local);
            let spec = format!("{active}:{}", prev_local.display());
            calls.push((self.call(server, &["-O", "cancel", "-R", &spec]), MUX_CHECK_TIMEOUT));
        }
        if remove_remote_files {
            let clean = format!("rm -f '{0}/{1}-'*.sock '{0}/{1}.path'", rev.remote_run, rev.name);
            let mut clean_call = self.call(server, &[]);
            clean_call.args.push(remote(&clean));
            calls.push((clean_call, MUX_FORWARD_TIMEOUT));
        }
        calls
    }

    /// Cancels only this process's `-R` tunnel without removing remote socket/path files.
    pub(crate) fn cancel_reverse_tunnel(&self, server: &Server, rev: &ReverseForward, alive: bool) {
        if !alive {
            return;
        }
        for (call, limit) in self.reverse_teardown_calls(server, rev, false) {
            let mut cmd = call.command();
            let _ = run_bounded(&mut cmd, limit);
        }
    }

    /// Cancels a tracked reverse forward on `server` and removes its remote socket/path files.
    pub(crate) fn cancel_reverse_forward(&self, server: &Server, rev: &ReverseForward, alive: bool) {
        if !alive {
            return;
        }
        for (call, limit) in self.reverse_teardown_calls(server, rev, true) {
            let mut cmd = call.command();
            let _ = run_bounded(&mut cmd, limit);
        }
    }
}

#[cfg(test)]
#[path = "reverse_tests.rs"]
mod tests;
