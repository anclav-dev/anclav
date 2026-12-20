//! Per-server `ControlMaster` lifecycle, serialized per server via `gate`:
//! opening/reconnecting with back-off, restoring forwards, and tearing down
//! stale forwards when a machine stops or is deleted.

#[path = "master_forwards.rs"]
mod forwards;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::PoisonError;
use std::time::{Duration, Instant};

use anclav_app::{AdapterError, Unreached};
use anclav_domain::{Server, ServerHop, ServerId, ServerKey, ServerSecrets};

use crate::agent;
use crate::bounded;
use crate::command::{PERSIST_S, path_value, remote};
use crate::route::{OpenedWith, Relay};
use crate::{Open, Result, SshRemote};

pub(crate) const MUX_CHECK_TIMEOUT: Duration = Duration::from_secs(10);
pub(crate) const MUX_FORWARD_TIMEOUT: Duration = Duration::from_secs(15);
const MASTER_DIRECT_TIMEOUT: Duration = Duration::from_secs(25);
const MASTER_ROUTED_TIMEOUT: Duration = Duration::from_secs(55);

/// Runs a short-lived local or control-socket `ssh` command with an explicit deadline.
pub(crate) fn run_bounded(cmd: &mut Command, limit: Duration) -> Result<Output> {
    let child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    bounded::finish(
        child,
        bounded::Limits::within(limit),
        Box::new(|_, _| Ok(())),
        &mut |_| {},
    )
}

fn parse_master_pid(stderr: &[u8]) -> Option<u32> {
    String::from_utf8_lossy(stderr)
        .split("pid=")
        .nth(1)?
        .split(')')
        .next()?
        .trim()
        .parse()
        .ok()
}

pub(crate) fn is_mux_error(stderr: &str) -> bool {
    const NEEDLES: [&str; 7] = [
        "Control socket",
        "mux",
        "ControlPath",
        "Master",
        "Connection closed",
        "Broken pipe",
        "Connection reset",
    ];
    NEEDLES.iter().any(|n| stderr.contains(n))
}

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

    fn control_path(&self, id: &ServerId) -> PathBuf {
        self.run.join(format!("s-{id}.ctl"))
    }

    /// Checks whether the server's `ControlMaster` answers `-O check`, returning `(alive, pid)`.
    pub(crate) fn check_master(&self, server: &Server) -> (bool, Option<u32>) {
        let call = self.call(server, &["-O", "check"]);
        let mut cmd = call.command();
        match run_bounded(&mut cmd, MUX_CHECK_TIMEOUT) {
            Ok(out) if out.status.success() => (true, parse_master_pid(&out.stderr)),
            _ => (false, None),
        }
    }

    /// The pid of the server's connection (its `ControlMaster`'s `ssh`), while it is up.
    pub(crate) fn master_pid(&self, server: &Server) -> Option<u32> {
        self.check_master(server).1
    }

    /// Returns `(guest_port, local_port, master_pid)` for TCP forwards active on `dir`.
    pub(crate) fn active_tcp_forwards(&self, dir: &Path) -> Vec<(u16, u16, u32)> {
        self.lock()
            .values()
            .filter(|o| o.link.generation > 0)
            .filter_map(|o| o.link.master_pid.map(|pid| (pid, o)))
            .flat_map(|(pid, o)| {
                o.link
                    .tcp_forwards
                    .iter()
                    .filter(move |t| t.dir == dir && t.forwarded_on == o.link.generation)
                    .map(move |t| (t.guest_port, t.local_port, pid))
            })
            .collect()
    }

    /// Tears down a wedged/dead master on mux failure, records backoff, and returns `Unreached`.
    pub(crate) fn fail_mux(&self, server: &Server, reason: String) -> AdapterError {
        self.exit_master(&server.id);
        if let Some(open) = self.lock().get_mut(&server.id) {
            open.link
                .failed(Instant::now(), (ServerHop::Server, reason.clone()));
        }
        Box::new(Unreached {
            hop: ServerHop::Server,
            reason,
        })
    }

    pub(crate) fn master_locked(&self, server: &Server) -> Result<()> {
        // Never reuse a live connection opened via a different route.
        if self.opened_otherwise(server) {
            self.exit_master(&server.id);
        } else if let (true, pid) = self.check_master(server) {
            // Reused ControlMaster across restart starts with generation == 0.
            if let Some(open) = self.lock().get_mut(&server.id) {
                if open.link.is_unopened() {
                    open.link.opened();
                    open.opened_with = Some(OpenedWith::of(open.relay.as_ref().map(Relay::key)));
                }
                open.link.master_pid = pid;
            }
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
        agent::remove(&self.control_path(&server.id))?;
        let persist = format!("ControlPersist={PERSIST_S}");
        let limit = if server.routed() {
            MASTER_ROUTED_TIMEOUT
        } else {
            MASTER_DIRECT_TIMEOUT
        };
        let call = self.call(server, &["-o", "ControlMaster=yes", "-o", &persist]);
        let mut cmd = call.command();
        cmd.arg(remote("true"));
        let ran = run_bounded(&mut cmd, limit);
        drop(call);
        if let Ok(out) = &ran
            && out.status.success()
        {
            let (alive, pid) = self.check_master(server);
            if !alive {
                return Err(self.fail_mux(server, "ControlMaster exited before accepting forwards".into()));
            }
            {
                let mut all = self.lock();
                let open = all.get_mut(&server.id).ok_or("the server is not connected")?;
                open.link.opened();
                open.link.master_pid = pid;
                open.opened_with = Some(OpenedWith::of(open.relay.as_ref().map(Relay::key)));
            }
            return self.set_forwards_locked(server);
        }
        let _ = agent::remove(&self.control_path(&server.id));
        let mut all = self.lock();
        let open = all.get_mut(&server.id).ok_or("the server is not connected")?;
        let (hop, reason) = open
            .relay
            .as_ref()
            .and_then(Relay::failure)
            .unwrap_or_else(|| match ran {
                Ok(out) => {
                    let said = String::from_utf8_lossy(&out.stderr).trim().to_owned();
                    let why = if said.is_empty() {
                        format!("ssh ended without a reason ({})", out.status)
                    } else {
                        said
                    };
                    (ServerHop::Server, why)
                }
                Err(e) => (ServerHop::Server, e.to_string()),
            });
        open.link.failed(now, (hop, reason.clone()));
        Err(Box::new(Unreached { hop, reason }))
    }

    /// Ends the server's running connection (its `ControlMaster`), if any; its
    /// forwards go with it. Its next use opens a new one.
    pub(crate) fn exit_master(&self, id: &ServerId) {
        let control = self.control_path(id);
        if control.exists() {
            let mut cmd = Command::new(crate::command::host_program("ssh"));
            cmd.env_clear()
                .args(["-F", "none", "-o"])
                .arg(format!("ControlPath={}", path_value(&control)))
                .args(["-O", "exit", "--", "server"]);
            let _ = run_bounded(&mut cmd, MUX_CHECK_TIMEOUT);
            let _ = agent::remove(&control);
        }
        if let Some(open) = self.lock().get_mut(id) {
            open.opened_with = None;
            open.link.master_pid = None;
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
        let has_open = self.lock().get_mut(&server.id).is_some_and(|open| {
            if try_now {
                open.link.try_now();
            }
            true
        });
        if has_open {
            self.master(server)
        } else {
            anclav_app::RemoteHost::connect(self, server, &secrets()?)
        }
    }
}
