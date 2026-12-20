//! Local Unix-socket and TCP port forwarding helpers for [`SshRemote`].

use std::path::Path;
use std::sync::PoisonError;

use anclav_domain::Server;

use super::{MUX_CHECK_TIMEOUT, MUX_FORWARD_TIMEOUT, is_mux_error, run_bounded};
use crate::agent;
use crate::{Result, SshRemote};

impl SshRemote {
    fn cancel_local(&self, server: &Server, spec: &str) {
        let call = self.call(server, &["-O", "cancel", "-L", spec]);
        let mut cmd = call.command();
        let _ = run_bounded(&mut cmd, MUX_CHECK_TIMEOUT);
    }

    fn forward_local_op(&self, server: &Server, spec: &str, label: &str) -> Result<()> {
        let call = self.call(server, &["-O", "forward", "-L", spec]);
        let mut cmd = call.command();
        let out = run_bounded(&mut cmd, MUX_FORWARD_TIMEOUT)
            .map_err(|e| self.fail_mux(server, format!("{label}: {e}")))?;
        if !out.status.success() {
            let said = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            let msg = format!("{label}: {said}");
            if is_mux_error(&said) || !self.check_master(server).0 {
                return Err(self.fail_mux(server, msg));
            }
            return Err(msg.into());
        }
        Ok(())
    }

    /// Sets the forwards this connection does not have yet (caller holds `gate`).
    pub(crate) fn set_forwards_locked(&self, server: &Server) -> Result<()> {
        let (pending, pending_rev, pending_tcp) = match self.lock().get(&server.id) {
            Some(open) => (
                open.link.pending(),
                open.link.pending_reverse(),
                open.link.pending_tcp(),
            ),
            None => return Ok(()),
        };
        for (local, remote_path) in pending {
            let spec = format!("{}:{remote_path}", local.display());
            // A reused live ControlMaster may already hold this forward; cancel
            // it best-effort so `-O forward -L` does not fail on a duplicate.
            self.cancel_local(server, &spec);
            // One a dropped connection left behind would refuse the new one.
            agent::remove(&local)?;
            self.forward_local_op(server, &spec, "forward")?;
            if let Some(open) = self.lock().get_mut(&server.id) {
                open.link.set(&local);
            }
        }
        self.apply_reverse_forwards_locked(server, pending_rev)?;
        for (dir, local_port, guest_port) in pending_tcp {
            let spec = format!("127.0.0.1:{local_port}:127.0.0.1:{guest_port}");
            self.cancel_local(server, &spec);
            self.forward_local_op(server, &spec, "port forward")?;
            if let Some(open) = self.lock().get_mut(&server.id) {
                open.link.set_tcp(&dir, guest_port);
            }
        }
        Ok(())
    }

    /// Registers a tracked TCP `-L` forward on `server` so SSH reconnect restores it
    /// and [`Self::unforward_dir`] cleans it up.
    pub fn forward_tcp(&self, server: &Server, dir: &Path, local_port: u16, guest_port: u16) -> Result<()> {
        let gate = self.gate(&server.id);
        let _guard = gate.lock().unwrap_or_else(PoisonError::into_inner);
        let old_local = {
            let mut all = self.lock();
            let open = all.get_mut(&server.id).ok_or("the server is not connected")?;
            open.link.want_tcp(dir.to_owned(), local_port, guest_port).1
        };
        if let Some(old_port) = old_local {
            let spec = format!("127.0.0.1:{old_port}:127.0.0.1:{guest_port}");
            self.cancel_local(server, &spec);
        }
        if let Err(err) = self.master_locked(server) {
            if let Some(open) = self.lock().get_mut(&server.id) {
                open.link.forget_tcp(dir, guest_port);
            }
            return Err(err);
        }
        Ok(())
    }

    /// Cancels and forgets a tracked TCP `-L` forward for `(dir, guest_port)`.
    pub fn unforward_tcp(&self, server: &Server, dir: &Path, guest_port: u16, fallback_local: Option<u16>) {
        let gate = self.gate(&server.id);
        let _guard = gate.lock().unwrap_or_else(PoisonError::into_inner);
        let local_port = self
            .lock()
            .get_mut(&server.id)
            .and_then(|o| o.link.forget_tcp(dir, guest_port))
            .map(|t| t.local_port)
            .or(fallback_local);
        if let Some(local_port) = local_port {
            let spec = format!("127.0.0.1:{local_port}:127.0.0.1:{guest_port}");
            self.cancel_local(server, &spec);
        }
    }

    /// Drops every tracked forward under `dir`, cancels it on a live master
    /// (best effort), and removes the local socket files.
    pub fn unforward_dir(&self, server: Option<&Server>, dir: &Path) {
        let Some(server) = server else {
            let mut removed = Vec::new();
            for open in self.lock().values_mut() {
                removed.extend(open.link.forget_under(dir));
                let _ = open.link.forget_reverse_under(dir);
                let _ = open.link.forget_tcp_under(dir);
            }
            for (local, _) in removed {
                let _ = agent::remove(&local);
            }
            return;
        };
        let gate = self.gate(&server.id);
        let _guard = gate.lock().unwrap_or_else(PoisonError::into_inner);
        let (removed, removed_rev, removed_tcp) = self
            .lock()
            .get_mut(&server.id)
            .map(|o| {
                (
                    o.link.forget_under(dir),
                    o.link.forget_reverse_under(dir),
                    o.link.forget_tcp_under(dir),
                )
            })
            .unwrap_or_default();
        if removed.is_empty() && removed_rev.is_empty() && removed_tcp.is_empty() {
            return;
        }
        let alive = self.check_master(server).0;
        for (local, remote_path) in removed {
            if alive {
                self.cancel_local(server, &format!("{}:{remote_path}", local.display()));
            }
            let _ = agent::remove(&local);
        }
        for rev in removed_rev {
            self.cancel_reverse_forward(server, &rev, alive);
        }
        if alive {
            for tcp in removed_tcp {
                let spec = format!("127.0.0.1:{}:127.0.0.1:{}", tcp.local_port, tcp.guest_port);
                self.cancel_local(server, &spec);
            }
        }
    }
}
