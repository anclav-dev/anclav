//! Per-server `ControlMaster` lifecycle, serialized per server via `gate`:
//! opening/reconnecting with back-off, restoring forwards, and tearing down
//! stale forwards when a machine stops or is deleted.

use std::path::Path;
use std::process::Stdio;
use std::sync::PoisonError;
use std::time::Instant;

use anclav_app::Unreached;
use anclav_domain::{Server, ServerHop, ServerSecrets};

use crate::agent;
use crate::command::{PERSIST_S, remote};
use crate::route::Relay;
use crate::{Result, SshRemote};

impl SshRemote {
    /// The connection is up, or is opened again the same way (the same agent,
    /// the same route): never another way, and never sooner than the back-off
    /// allows after a failure. A new connection gets its forwards again.
    pub(crate) fn master(&self, server: &Server) -> Result<()> {
        let gate = self.gate(&server.id);
        let _guard = gate.lock().unwrap_or_else(PoisonError::into_inner);
        self.master_locked(server)
    }

    pub(crate) fn master_locked(&self, server: &Server) -> Result<()> {
        if self
            .call(server, &["-O", "check"])
            .command()
            .output()?
            .status
            .success()
        {
            return self.set_forwards_locked(server);
        }
        let now = Instant::now();
        {
            let mut all = self.lock();
            let open = all.get_mut(&server.id).ok_or("the server is not connected")?;
            if let Some(wait) = open.link.wait(now) {
                let (hop, reason) = open
                    .link
                    .last_error
                    .clone()
                    .unwrap_or((ServerHop::Server, "no connection".into()));
                let reason = format!("{reason} (next try in {} s)", wait.as_secs().max(1));
                return Err(Box::new(Unreached { hop, reason }));
            }
            if let Some(relay) = &open.relay {
                relay.clear();
            }
        }
        let persist = format!("ControlPersist={PERSIST_S}");
        let out = self
            .call(server, &["-o", "ControlMaster=yes", "-o", &persist])
            .command()
            .arg(remote("true"))
            .stdin(Stdio::null())
            .output()?;
        let mut all = self.lock();
        let open = all.get_mut(&server.id).ok_or("the server is not connected")?;
        if out.status.success() {
            open.link.opened();
            drop(all);
            return self.set_forwards_locked(server);
        }
        let routed = open.relay.as_ref().and_then(Relay::failure);
        let (hop, reason) = routed.unwrap_or_else(|| {
            let said = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            let reason = if said.is_empty() {
                format!("ssh ended without a reason ({})", out.status)
            } else {
                said
            };
            (ServerHop::Server, reason)
        });
        open.link.failed(now, (hop, reason.clone()));
        Err(Box::new(Unreached { hop, reason }))
    }

    /// Sets the forwards this connection does not have yet (caller holds `gate`).
    pub(crate) fn set_forwards_locked(&self, server: &Server) -> Result<()> {
        let pending = match self.lock().get(&server.id) {
            Some(open) => open.link.pending(),
            None => return Ok(()),
        };
        for (local, remote_path) in pending {
            // One a dropped connection left behind would refuse the new one.
            agent::remove(&local)?;
            let spec = format!("{}:{remote_path}", local.display());
            let out = self
                .call(server, &["-O", "forward", "-L", &spec])
                .command()
                .output()?;
            if !out.status.success() {
                return Err(format!("forward: {}", String::from_utf8_lossy(&out.stderr).trim()).into());
            }
            if let Some(open) = self.lock().get_mut(&server.id) {
                open.link.set(&local);
            }
        }
        Ok(())
    }

    /// Drops every tracked forward under `dir`, cancels it on a live master
    /// (best effort), and removes the local socket files.
    pub fn unforward_dir(&self, server: Option<&Server>, dir: &Path) {
        if let Some(server) = server {
            let gate = self.gate(&server.id);
            let _guard = gate.lock().unwrap_or_else(PoisonError::into_inner);
            let removed = self
                .lock()
                .get_mut(&server.id)
                .map(|o| o.link.forget_under(dir))
                .unwrap_or_default();
            if removed.is_empty() {
                return;
            }
            let alive = self
                .call(server, &["-O", "check"])
                .command()
                .output()
                .is_ok_and(|o| o.status.success());
            for (local, remote_path) in removed {
                if alive {
                    let spec = format!("{}:{remote_path}", local.display());
                    let _ = self
                        .call(server, &["-O", "cancel", "-L", &spec])
                        .command()
                        .output();
                }
                let _ = agent::remove(&local);
            }
            return;
        }
        let mut removed = Vec::new();
        for open in self.lock().values_mut() {
            removed.extend(open.link.forget_under(dir));
        }
        for (local, _) in removed {
            let _ = agent::remove(&local);
        }
    }

    /// Opens or reuses the server's connection, bypassing back-off (user action).
    pub fn reach(&self, server: &Server, secrets: impl FnOnce() -> Result<ServerSecrets>) -> Result<()> {
        self.reach_mode(server, secrets, true)
    }

    /// Same as [`Self::reach`], respecting back-off for background status checks.
    pub(crate) fn reach_backed_off(
        &self,
        server: &Server,
        secrets: impl FnOnce() -> Result<ServerSecrets>,
    ) -> Result<()> {
        self.reach_mode(server, secrets, false)
    }

    fn reach_mode(
        &self,
        server: &Server,
        secrets: impl FnOnce() -> Result<ServerSecrets>,
        try_now: bool,
    ) -> Result<()> {
        let has_open = {
            let mut all = self.lock();
            if let Some(open) = all.get_mut(&server.id) {
                if try_now {
                    open.link.try_now();
                }
                true
            } else {
                false
            }
        };
        if has_open {
            return self.master(server);
        }
        anclav_app::RemoteHost::connect(self, server, &secrets()?)
    }
}
