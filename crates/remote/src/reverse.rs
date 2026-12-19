//! Named SSH `-R` reverse Unix-socket forwards with socket rotation and
//! atomic `<name>.path` publication (ADR 0032, ADR 0038).
//!
//! A single server profile can hold multiple independent reverse forwards in the
//! same `remote_run` folder (e.g., `"api-proxy"` for Direct VPS API keys and
//! `"host-build"` for Computer Tools), keyed by `(remote_run, name)`.

use std::path::{Path, PathBuf};
use std::sync::PoisonError;

use anclav_domain::Server;

use crate::command::{plain_remote, remote};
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
        self.cancel_reverse_forward(server, &rev, alive);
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
                let mut cmd = self.call(server, &["-O", "cancel", "-R", &spec]).command();
                let _ = run_bounded(&mut cmd, MUX_CHECK_TIMEOUT);
            }
            let next_gen = rev.sock_gen.saturating_add(1);
            let remote_sock = format!("{}/{}-{next_gen}.sock", rev.remote_run, rev.name);
            let path_file = format!("{}/{}.path", rev.remote_run, rev.name);
            // Unlink stale sockets first so Ubuntu/Debian `StreamLocalBindUnlink no`
            // never rejects `-O forward -R` after host sleep or Wi-Fi drop.
            let clean = format!("rm -f '{}/{}-'*.sock", rev.remote_run, rev.name);
            let mut clean_cmd = self.call(server, &[]).command();
            clean_cmd.arg(remote(&clean));
            let _ = run_bounded(&mut clean_cmd, MUX_FORWARD_TIMEOUT);
            let spec = format!("{remote_sock}:{}", rev.local.display());
            let mut fwd_cmd = self.call(server, &["-O", "forward", "-R", &spec]).command();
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
            let mut pub_cmd = self.call(server, &[]).command();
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

    /// Cancels a tracked reverse forward on `server` and removes its remote socket/path files.
    pub(crate) fn cancel_reverse_forward(&self, server: &Server, rev: &ReverseForward, alive: bool) {
        if !alive {
            return;
        }
        if let Some(active) = &rev.active_remote {
            let prev_local = rev.active_local.as_ref().unwrap_or(&rev.local);
            let spec = format!("{active}:{}", prev_local.display());
            let mut cmd = self.call(server, &["-O", "cancel", "-R", &spec]).command();
            let _ = run_bounded(&mut cmd, MUX_CHECK_TIMEOUT);
        }
        let clean = format!("rm -f '{0}/{1}-'*.sock '{0}/{1}.path'", rev.remote_run, rev.name);
        let mut clean_cmd = self.call(server, &[]).command();
        clean_cmd.arg(remote(&clean));
        let _ = run_bounded(&mut clean_cmd, MUX_FORWARD_TIMEOUT);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests fail by panicking")]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::reconnect::Link;

    #[test]
    fn valid_reverse_name_allows_plain_ascii_kebab_and_rejects_shell_chars() {
        for ok in ["api-proxy", "host-build", "a", "x1-y2"] {
            assert!(valid_reverse_name(ok).is_ok(), "{ok}");
        }
        for bad in ["", "-lead", "trail-", "A", "a_b", "a/b", "a b", "a;rm"] {
            assert!(valid_reverse_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn link_tracks_api_proxy_and_host_build_simultaneously_per_remote_run() {
        let mut link = Link::default();
        link.opened();
        let dir = PathBuf::from("/tmp/anclav/m-1234567890ab");
        let vp = dir.join("vp-1-0.sock");
        let hb = dir.join("hb-1-0.sock");

        assert!(link.want_reverse(vp.clone(), "/r/p1".into()));
        assert!(link.want_reverse_named(hb.clone(), "/r/p1".into(), HOST_BUILD_NAME.into()));
        assert_eq!(link.pending_reverse().len(), 2);

        link.set_reverse(
            "/r/p1",
            API_PROXY_NAME,
            "/r/p1/api-proxy-1.sock".into(),
            vp.clone(),
            1,
        );
        link.set_reverse(
            "/r/p1",
            HOST_BUILD_NAME,
            "/r/p1/host-build-1.sock".into(),
            hb.clone(),
            1,
        );
        assert!(link.pending_reverse().is_empty());

        // Rotating host-build to a new local socket preserves active_local for `-O cancel -R`.
        let hb2 = dir.join("hb-1-1.sock");
        assert!(link.want_reverse_named(hb2.clone(), "/r/p1".into(), HOST_BUILD_NAME.into()));
        let pending = link.pending_reverse();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].local, hb2);
        assert_eq!(pending[0].active_local.as_ref(), Some(&hb));
        link.set_reverse(
            "/r/p1",
            HOST_BUILD_NAME,
            "/r/p1/host-build-2.sock".into(),
            hb2.clone(),
            2,
        );

        // Forgetting only host-build keeps api-proxy intact.
        let removed = link.forget_reverse_named("/r/p1", HOST_BUILD_NAME).unwrap();
        assert_eq!(removed.name, HOST_BUILD_NAME);
        assert_eq!(removed.local, hb2);
        assert_eq!(removed.active_local.as_ref(), Some(&hb2));
        assert_eq!(link.reverse_forwards.len(), 1);
        assert_eq!(link.reverse_forwards[0].name, API_PROXY_NAME);

        // Re-adding host-build and forgetting the whole dir clears both.
        assert!(link.want_reverse_named(hb, "/r/p1".into(), HOST_BUILD_NAME.into()));
        let both = link.forget_reverse_under(&dir);
        assert_eq!(both.len(), 2);
        assert!(link.reverse_forwards.is_empty());
    }
}
