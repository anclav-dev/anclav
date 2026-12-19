//! Host ports forwarded to a Direct VPS profile's services (ADR 0032). The
//! forward lives in the server's one connection, which every process of this
//! computer shares and which outlives the process that asked for it; so the
//! record of it does too: `held/<machine>.ports.json` (see `held_files`).
//! Whichever process lists, closes or stops the profile finds every forward,
//! and cancels it by its host port on that shared connection.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;

use rustix::process::{Pid, test_kill_process};
use tokio::net::TcpSocket;

use anclav_app::{ProfileStore, RuntimeStatus, SecretVault, ServerStore, ServerVault};
use anclav_domain::{ProfileId, Server};
use serde::{Deserialize, Serialize};

use crate::held_files;
use crate::machines::{RemoteMachines, Result, short_dir_name};

/// One forward: `127.0.0.1:<host_port>` here to `127.0.0.1:<guest_port>` there,
/// held by the server's connection whose `ssh` is `master` (none: a record
/// written before masters were kept, never trusted).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Forward {
    guest_port: u16,
    host_port: u16,
    #[serde(default)]
    master: Option<u32>,
}

/// Probes or reserves `127.0.0.1:<port>` without `SO_REUSEADDR` so a wildcard
/// (`0.0.0.0:<port>`) or `TIME_WAIT` socket cannot masquerade as free.
fn bind_exclusive(port: u16) -> std::io::Result<TcpSocket> {
    let socket = TcpSocket::new_v4()?;
    socket.set_reuseaddr(false)?;
    socket.bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port)))?;
    Ok(socket)
}

impl Forward {
    /// Whether the forward is still there: the connection that held it lives,
    /// and its port is listened on. A port alone says nothing: once the
    /// connection went away (it idled out, the computer slept), another
    /// program may listen there, and requests meant for the server would reach it.
    fn live(&self) -> bool {
        let master_lives = self
            .master
            .and_then(|pid| i32::try_from(pid).ok())
            .and_then(Pid::from_raw)
            .is_some_and(|pid| test_kill_process(pid).is_ok());
        master_lives && bind_exclusive(self.host_port).is_err()
    }
}

/// Updates stale `master` PIDs in `all` for forwards restored on a new `ControlMaster`.
fn reconcile_master_pids(all: &mut Vec<Forward>, active: &[(u16, u16, u32)]) -> bool {
    let mut changed = false;
    for &(guest_port, host_port, new_pid) in active {
        if let Some(entry) = all
            .iter_mut()
            .find(|f| f.guest_port == guest_port && f.host_port == host_port)
        {
            if entry.master != Some(new_pid) {
                entry.master = Some(new_pid);
                changed = true;
            }
        } else {
            all.push(Forward {
                guest_port,
                host_port,
                master: Some(new_pid),
            });
            changed = true;
        }
    }
    changed
}

impl<P, S, K> RemoteMachines<P, S, K> {
    fn ports_files(&self, id: &ProfileId) -> (PathBuf, PathBuf) {
        let short = short_dir_name(id);
        (
            held_files::path(&self.state_root, &short, "ports.lock"),
            held_files::path(&self.state_root, &short, "ports.json"),
        )
    }

    /// Changes profile `id`'s forwards as every process sees them.
    fn change_ports<R>(
        &self,
        id: &ProfileId,
        change: impl FnOnce(&mut Vec<Forward>) -> (R, bool),
    ) -> Result<R> {
        let (lock, file) = self.ports_files(id);
        Ok(held_files::update(&lock, &file, change)?)
    }

    /// Reconciles `ports.json` master PIDs after `ControlMaster` reconnect restored TCP forwards.
    fn reconcile_ports(&self, id: &ProfileId) {
        let active = self.remote.active_tcp_forwards(&self.dir(id));
        if active.is_empty() {
            return;
        }
        let (_, file) = self.ports_files(id);
        let current = held_files::read::<Vec<Forward>>(&file).unwrap_or_default();
        let needs_update = active.iter().any(|&(guest, host, pid)| {
            !current
                .iter()
                .any(|f| f.guest_port == guest && f.host_port == host && f.master == Some(pid))
        });
        if needs_update {
            let _ = self.change_ports(id, |all| ((), reconcile_master_pids(all, &active)));
        }
    }

    /// Profile `id`'s forwards that are still there.
    fn live_ports(&self, id: &ProfileId) -> Vec<Forward> {
        self.reconcile_ports(id);
        let (_, file) = self.ports_files(id);
        held_files::read::<Vec<Forward>>(&file)
            .unwrap_or_default()
            .into_iter()
            .filter(Forward::live)
            .collect()
    }

    /// Merges profile `id`'s forwarded host ports into its status's ports.
    pub(crate) fn with_direct_ports(&self, id: &ProfileId, mut status: RuntimeStatus) -> RuntimeStatus {
        let RuntimeStatus::Running { ports, .. } = &mut status else {
            return status;
        };
        for forward in self.live_ports(id) {
            if let Some(row) = ports.iter_mut().find(|p| p.guest_port == forward.guest_port) {
                row.host_port = Some(forward.host_port);
            }
        }
        status
    }
}

impl<P: ProfileStore, S: ServerStore, K: ServerVault + SecretVault> RemoteMachines<P, S, K> {
    pub(crate) fn direct_port_open(&self, server: &Server, id: &ProfileId, guest_port: u16) -> Result<u16> {
        self.remote
            .reach(server, || ServerVault::get(&self.vault, &server.id))?;
        self.reconcile_ports(id);
        let dir = self.dir(id);
        self.change_ports(id, |all| {
            if let Some(kept) = all.iter().find(|f| f.guest_port == guest_port)
                && kept.live()
            {
                return (Ok(kept.host_port), false);
            }
            all.retain(|f| f.guest_port != guest_port);
            let opened = (|| -> Result<(u16, Option<u32>)> {
                let host_port = bind_exclusive(guest_port)
                    .or_else(|_| bind_exclusive(0))?
                    .local_addr()?
                    .port();
                self.remote.forward_tcp(server, &dir, host_port, guest_port)?;
                Ok((host_port, self.remote.master_pid(server)))
            })();
            if let Ok((host_port, master)) = opened {
                all.push(Forward {
                    guest_port,
                    host_port,
                    master,
                });
            }
            (opened.map(|(port, _)| port), true)
        })?
    }

    pub(crate) fn direct_port_close(&self, server: &Server, id: &ProfileId, guest_port: u16) {
        let closed = self.change_ports(id, |all| {
            let found = all.iter().position(|f| f.guest_port == guest_port);
            (found.map(|at| all.remove(at).host_port), found.is_some())
        });
        let _ = self
            .remote
            .reach(server, || ServerVault::get(&self.vault, &server.id));
        self.remote
            .unforward_tcp(server, &self.dir(id), guest_port, closed.ok().flatten());
    }

    /// Cancels every forward of profile `id` (its machine stopped), whoever
    /// opened it; with no server at hand they are only forgotten.
    pub(crate) fn close_all_direct_ports(&self, server: Option<&Server>, id: &ProfileId) {
        let all = self
            .change_ports(id, |all| {
                let taken = std::mem::take(all);
                let any = !taken.is_empty();
                (taken, any)
            })
            .unwrap_or_default();
        if let Some(server) = server {
            let dir = self.dir(id);
            for forward in all {
                self.remote
                    .unforward_tcp(server, &dir, forward.guest_port, Some(forward.host_port));
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests fail by panicking")]
mod tests {
    use std::net::TcpListener;

    use super::*;

    #[test]
    fn bind_exclusive_rejects_occupied_and_wildcard_ports() {
        let loopback = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = loopback.local_addr().unwrap().port();
        assert!(bind_exclusive(port).is_err(), "occupied loopback port must fail");

        let wildcard = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)).unwrap();
        let wild_port = wildcard.local_addr().unwrap().port();
        assert!(
            bind_exclusive(wild_port).is_err(),
            "wildcard 0.0.0.0 listener must block exclusive loopback bind"
        );
    }

    #[test]
    fn reconcile_master_pids_updates_stale_entries_on_reconnect() {
        let mut all = vec![Forward {
            guest_port: 3000,
            host_port: 3000,
            master: Some(1111),
        }];
        assert!(reconcile_master_pids(&mut all, &[(3000, 3000, 2222)]));
        assert_eq!(all[0].master, Some(2222));
        assert!(!reconcile_master_pids(&mut all, &[(3000, 3000, 2222)]));
    }
}
