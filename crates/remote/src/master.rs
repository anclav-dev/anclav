//! Per-server `ControlMaster` lifecycle, serialized per server via `gate`:
//! opening/reconnecting with back-off, restoring forwards, and tearing down
//! stale forwards when a machine stops or is deleted.

use std::path::Path;
use std::process::Stdio;
use std::sync::PoisonError;
use std::time::Instant;

use anclav_app::Unreached;
use anclav_domain::{Server, ServerHop, ServerId, ServerKey, ServerSecrets};

use crate::agent;
use crate::command::{PERSIST_S, remote};
use crate::route::{OpenedWith, Relay};
use crate::{Open, Result, SshRemote};

impl SshRemote {
    /// The connection is up, or is opened again the same way (the same agent,
    /// the same route): never another way, and never sooner than the back-off
    /// allows after a failure. A new connection gets its forwards again.
    pub(crate) fn master(&self, server: &Server) -> Result<()> {
        let gate = self.gate(&server.id);
        let _guard = gate.lock().unwrap_or_else(PoisonError::into_inner);
        self.master_locked(server)
    }

    /// Whether the server's running connection was opened another way than
    /// it is kept now.
    fn opened_otherwise(&self, server: &Server) -> bool {
        let all = self.lock();
        let Some(open) = all.get(&server.id) else {
            return false;
        };
        open.opened_with.as_ref().is_some_and(|with| {
            let by_route = matches!(with, OpenedWith::Route(_));
            by_route != server.routed()
                || (by_route && *with != OpenedWith::of(open.relay.as_ref().map(Relay::key)))
        })
    }

    /// The pid of the server's connection (its `ControlMaster`'s `ssh`), while it is up.
    pub(crate) fn master_pid(&self, server: &Server) -> Option<u32> {
        let out = self.call(server, &["-O", "check"]).command().output().ok()?;
        if !out.status.success() {
            return None;
        }
        let said = String::from_utf8_lossy(&out.stderr);
        said.split("pid=").nth(1)?.split(')').next()?.trim().parse().ok()
    }

    pub(crate) fn master_locked(&self, server: &Server) -> Result<()> {
        // A live connection opened another way than the server is kept now
        // (directly before a route was set, or through another route) is never
        // used: whatever path got here, it is closed and opened anew.
        if self.opened_otherwise(server) {
            self.exit_master(&server.id);
        } else if self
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
            self.restore_key(server, open)?;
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
            open.opened_with = Some(OpenedWith::of(open.relay.as_ref().map(Relay::key)));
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

    /// Ends the server's running connection (its `ControlMaster`), if any; its
    /// forwards go with it. Its next use opens a new one.
    pub(crate) fn exit_master(&self, id: &ServerId) {
        let control = self.run.join(format!("s-{id}.ctl"));
        if control.exists() {
            let _ = std::process::Command::new(crate::command::host_program("ssh"))
                .env_clear()
                .args(["-F", "none", "-o"])
                .arg(format!("ControlPath=\"{}\"", control.display()))
                .args(["-O", "exit", "--", "server"])
                .stdin(Stdio::null())
                .output();
        }
        if let Some(open) = self.lock().get_mut(id) {
            open.opened_with = None;
        }
    }

    /// What a new connection needs of a Keychain key, made again when the
    /// temporary folder's cleaner took it while the last one was up: the
    /// public half ssh offers (`IdentityFile`) and the agent's socket.
    fn restore_key(&self, server: &Server, open: &mut Open) -> Result<()> {
        let ServerKey::Keychain(public) = &server.key else {
            return Ok(());
        };
        let path = self.paths(server, false).public;
        if !path.exists() {
            std::fs::write(&path, format!("{}\n", public.as_str()))?;
        }
        if let Some(agent) = open.agent.as_mut() {
            agent.ensure()?;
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
        for (local, remote_run, prev_gen) in pending_rev {
            let next_gen = prev_gen.saturating_add(1);
            let remote_sock = format!("{remote_run}/api-proxy-{next_gen}.sock");
            let path_file = format!("{remote_run}/api-proxy.path");
            // Unlink stale sockets first so Ubuntu/Debian `StreamLocalBindUnlink no`
            // never rejects `-O forward -R` after MacBook sleep or Wi-Fi drop.
            let clean = format!("rm -f '{remote_run}/api-proxy-'*.sock");
            let _ = self
                .call(server, &[])
                .command()
                .arg(remote(&clean))
                .stdin(Stdio::null())
                .output();
            let spec = format!("{remote_sock}:{}", local.display());
            let out = self
                .call(server, &["-O", "forward", "-R", &spec])
                .command()
                .output()?;
            if !out.status.success() {
                return Err(
                    format!("reverse forward: {}", String::from_utf8_lossy(&out.stderr).trim()).into(),
                );
            }
            let publish = format!(
                "sh -c 'umask 077; printf \"%s\\n\" \"{remote_sock}\" > \"{path_file}.tmp\" && mv -f \"{path_file}.tmp\" \"{path_file}\"'"
            );
            let pub_out = self
                .call(server, &[])
                .command()
                .arg(remote(&publish))
                .stdin(Stdio::null())
                .output()?;
            if !pub_out.status.success() {
                return Err(format!(
                    "publish api-proxy.path: {}",
                    String::from_utf8_lossy(&pub_out.stderr).trim()
                )
                .into());
            }
            if let Some(open) = self.lock().get_mut(&server.id) {
                open.link.set_reverse(&local, remote_sock, next_gen);
            }
        }
        for (dir, local_port, guest_port) in pending_tcp {
            let spec = format!("127.0.0.1:{local_port}:127.0.0.1:{guest_port}");
            let out = self
                .call(server, &["-O", "forward", "-L", &spec])
                .command()
                .output()?;
            if !out.status.success() {
                return Err(format!("port forward: {}", String::from_utf8_lossy(&out.stderr).trim()).into());
            }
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
        {
            let mut all = self.lock();
            let open = all.get_mut(&server.id).ok_or("the server is not connected")?;
            open.link.want_tcp(dir.to_owned(), local_port, guest_port);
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
            let _ = self
                .call(server, &["-O", "cancel", "-L", &spec])
                .command()
                .output();
        }
    }

    /// Drops every tracked forward under `dir`, cancels it on a live master
    /// (best effort), and removes the local socket files.
    pub fn unforward_dir(&self, server: Option<&Server>, dir: &Path) {
        if let Some(server) = server {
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
            for rev in removed_rev {
                if alive {
                    if let Some(active) = &rev.active_remote {
                        let spec = format!("{active}:{}", rev.local.display());
                        let _ = self
                            .call(server, &["-O", "cancel", "-R", &spec])
                            .command()
                            .output();
                    }
                    let clean = format!(
                        "rm -f '{0}/api-proxy-'*.sock '{0}/api-proxy.path'",
                        rev.remote_run
                    );
                    let _ = self
                        .call(server, &[])
                        .command()
                        .arg(remote(&clean))
                        .stdin(Stdio::null())
                        .output();
                }
            }
            if alive {
                for tcp in removed_tcp {
                    let spec = format!("127.0.0.1:{}:127.0.0.1:{}", tcp.local_port, tcp.guest_port);
                    let _ = self
                        .call(server, &["-O", "cancel", "-L", &spec])
                        .command()
                        .output();
                }
            }
            return;
        }
        let mut removed = Vec::new();
        for open in self.lock().values_mut() {
            removed.extend(open.link.forget_under(dir));
            let _ = open.link.forget_reverse_under(dir);
            let _ = open.link.forget_tcp_under(dir);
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
