//! How the app's ssh is called for a server (its sockets in the private run
//! folder, its pinned host key, its route's socket), held apart from the open
//! connections so a route through another server can build that server's call
//! afresh at every connection (never a snapshot of an older route).

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

use anclav_domain::{Server, ServerId, ServerKey};

use crate::command::{Call, Paths, call};

/// Where a server's host key (or other per-server file) is, in the app's data.
pub(crate) type PerServer = Arc<dyn Fn(&ServerId) -> PathBuf + Send + Sync>;

#[derive(Clone)]
pub(crate) struct Caller {
    /// Joins ssh to a route's socket: `<pipe> proxy <socket>`.
    pub(crate) pipe: PathBuf,
    /// The app's private run folder (0700), for sockets.
    pub(crate) run: PathBuf,
    /// The person's home, for their keys in `~/.ssh`.
    pub(crate) home: PathBuf,
    pub(crate) known_hosts: PerServer,
}

impl Caller {
    pub(crate) fn paths(&self, server: &Server, routed: bool) -> Paths {
        let id = &server.id;
        Paths {
            control: self.run.join(format!("s-{id}.ctl")),
            agent: self.run.join(format!("s-{id}.agent")),
            public: self.run.join(format!("s-{id}.pub")),
            route: routed.then(|| self.run.join(format!("s-{id}.route"))),
            known_hosts: (self.known_hosts)(id),
            own_key: match &server.key {
                ServerKey::Own(name) => Some(self.home.join(".ssh").join(name.as_str())),
                ServerKey::Keychain(_) => None,
            },
        }
    }

    /// The ssh call for `server` with `extra` options before it.
    pub(crate) fn call(&self, server: &Server, extra: &[&str]) -> Call {
        let own_agent: Option<OsString> = std::env::var_os("SSH_AUTH_SOCK");
        let mut paths = self.paths(server, server.routed());
        let staged_key = crate::own_key_stage::stage_paths_own_key(&mut paths, &self.run);
        let mut ssh_call = call(server, &paths, &self.pipe, own_agent.as_ref(), extra);
        ssh_call.staged_key = staged_key;
        ssh_call
    }
}
