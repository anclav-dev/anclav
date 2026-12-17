//! Host ports forwarded to a Direct VPS profile's services (ADR 0032). The
//! forward lives in the server's one connection, which every process of this
//! computer shares and which outlives the process that asked for it; so the
//! record of it does too: `held/<machine>.ports.json` (see `held_files`).
//! Whichever process lists, closes or stops the profile finds every forward,
//! and cancels it by its host port on that shared connection.

use std::net::TcpListener;
use std::path::PathBuf;

use rustix::process::{Pid, test_kill_process};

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
        master_lives && TcpListener::bind(("127.0.0.1", self.host_port)).is_err()
    }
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

    /// Profile `id`'s forwards that are still there.
    fn live_ports(&self, id: &ProfileId) -> Vec<Forward> {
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
        let dir = self.dir(id);
        self.change_ports(id, |all| {
            if let Some(kept) = all.iter().find(|f| f.guest_port == guest_port)
                && kept.live()
            {
                return (Ok(kept.host_port), false);
            }
            all.retain(|f| f.guest_port != guest_port);
            let opened = (|| -> Result<(u16, Option<u32>)> {
                let host_port = TcpListener::bind(("127.0.0.1", guest_port))
                    .or_else(|_| TcpListener::bind("127.0.0.1:0"))?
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
