//! The person's servers over the system's OpenSSH (ADR 0019): one connection per
//! server (`ControlMaster`), shared by every command, upload and forwarded
//! socket; a key the app made reaches ssh through a private agent; a server with
//! a route is reached only through it.

mod agent;
mod askpass;
mod bounded;
mod caller;
mod command;
mod command_login;
mod direct_ports;
mod direct_vault;
mod entry;
mod entry_files;
mod entry_supervise;
mod exit_check;
mod held_files;
mod host_key;
mod keygen;
mod link;
mod link_serve;
mod machine_direct;
mod machine_files;
mod machine_runtime;
mod machines;
mod machines_status;
mod master;
mod once;
mod own_key_lock;
mod owner;
mod part_check;
mod parts;
mod reconnect;
mod route;
mod route_jump;
mod route_setup;
mod run_dir;
mod sync;
mod vault_dial;
mod vault_journal;
mod vault_proxy;
mod vault_routes;

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anclav_app::{AdapterError, HostKey, NewKey, OnceLogin, Ran, RemoteHost};
use anclav_domain::{Exit, KeyName, Server, ServerId, ServerKey, ServerSecrets};

use crate::agent::Agent;
use crate::bounded::upload_limits;
use crate::caller::{Caller, PerServer};
use crate::command::{Call, Paths, plain_remote, ran, remote, send};
use crate::reconnect::Link;
use crate::route::{OpenedWith, Relay};

pub use askpass::askpass_reply;
pub use bounded::TooSlow;
pub use command::Call as SshCall;
pub use entry::{SshEntryTunnel, entry_call};
pub use host_key::pinned_raw;
pub use link_serve::{GivenSecrets, machine_alive, serve_link};
pub use machines::RemoteMachines;
pub use parts::{LocalParts, MANIFEST};
pub use run_dir::short_run_dir;

pub(crate) type Result<T> = std::result::Result<T, AdapterError>;

/// What is open for one server.
#[derive(Debug, Default)]
pub(crate) struct Open {
    pub(crate) agent: Option<Agent>,
    pub(crate) relay: Option<Relay>,
    pub(crate) link: Link,
    /// How the running connection was opened; another route closes it rather
    /// than reusing it.
    pub(crate) opened_with: Option<OpenedWith>,
}

pub struct SshRemote {
    /// How ssh is called for a server: the pipe to a route's socket, the private
    /// run folder, the person's home and where host keys are pinned.
    caller: Caller,
    /// ssh's askpass for a one-time password login (`anclav` itself, as `pipe`).
    askpass: PathBuf,
    /// The app's private run folder (0700), for sockets.
    run: PathBuf,
    /// The person's home, for their keys in `~/.ssh`.
    home: PathBuf,
    /// Where each server's host key is pinned, in the app's data.
    known_hosts: PerServer,
    /// Where a server's route keeps Tor's state (the store's place for it).
    tor_state: Option<PerServer>,
    /// Another kept server and its secrets, for one reached through it.
    servers: Option<route_setup::ServersReader>,
    open: Mutex<HashMap<ServerId, Open>>,
    /// Per-server lock serializing `master()`, `set_forwards()`, `unforward_dir()` and `disconnect()`.
    gates: Mutex<HashMap<ServerId, Arc<Mutex<()>>>>,
}

impl std::fmt::Debug for SshRemote {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SshRemote")
            .field("run", &self.run)
            .finish_non_exhaustive()
    }
}

impl SshRemote {
    /// `run`: a private folder for sockets, with a short path (ssh's limit is
    /// 104 bytes); `home`: the person's, for `~/.ssh`.
    pub fn new(
        pipe: PathBuf,
        run: PathBuf,
        home: PathBuf,
        known_hosts: impl Fn(&ServerId) -> PathBuf + Send + Sync + 'static,
    ) -> Self {
        let known_hosts: PerServer = Arc::new(known_hosts);
        Self {
            caller: Caller {
                pipe: pipe.clone(),
                run: run.clone(),
                home: home.clone(),
                known_hosts: Arc::clone(&known_hosts),
            },
            askpass: pipe,
            run,
            home,
            known_hosts,
            tor_state: None,
            servers: None,
            open: Mutex::default(),
            gates: Mutex::default(),
        }
    }

    /// Another askpass program for a one-time password login (a test's).
    #[must_use]
    pub fn with_askpass(mut self, askpass: PathBuf) -> Self {
        self.askpass = askpass;
        self
    }

    /// Per-server gate; always acquired before `self.open`.
    pub(crate) fn gate(&self, id: &ServerId) -> Arc<Mutex<()>> {
        self.gates
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(id.clone())
            .or_default()
            .clone()
    }

    fn paths(&self, server: &Server, routed: bool) -> Paths {
        self.caller.paths(server, routed)
    }

    /// The ssh call for `server` with `extra` options before it.
    pub fn call(&self, server: &Server, extra: &[&str]) -> Call {
        self.caller.call(server, extra)
    }

    pub(crate) fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<ServerId, Open>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn pipe(&self) -> &Path {
        &self.caller.pipe
    }

    /// Ensures the server's private agent (for Keychain keys), returning its
    /// [`Paths`] for a standalone `ssh` of a machine's server link: it reaches
    /// the server only `through` the link's socket.
    pub(crate) fn prepare_link_login(
        &self,
        server: &Server,
        secrets: &ServerSecrets,
        through: &Path,
    ) -> Result<Paths> {
        let gate = self.gate(&server.id);
        let _guard = gate.lock().unwrap_or_else(PoisonError::into_inner);
        self.private_dirs(&server.id)?;
        let mut paths = self.paths(server, false);
        paths.route = Some(through.to_owned());
        run_dir::check_socket_path(&paths.agent)?;
        run_dir::check_socket_path(through)?;
        let mut all = self.lock();
        let open = all.entry(server.id.clone()).or_default();
        if let (ServerKey::Keychain(public), None) = (&server.key, &open.agent) {
            let key = secrets
                .key
                .as_ref()
                .ok_or("the server's key is not in the Keychain")?;
            std::fs::write(&paths.public, format!("{}\n", public.as_str()))?;
            open.agent = Some(Agent::start(&paths.agent, key)?);
        }
        Ok(paths)
    }

    /// Registers a reverse Unix-socket forward (`vault_proxy`) for `DirectHost`
    /// profiles with automatic socket rotation and sleep/wake recovery (ADR 0032).
    pub fn forward_reverse(&self, server: &Server, local: &Path, remote_run: &str) -> Result<()> {
        plain_remote(remote_run)?;
        run_dir::check_socket_path(local)?;
        let gate = self.gate(&server.id);
        let _guard = gate.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(open) = self.lock().get_mut(&server.id) {
            open.link.want_reverse(local.to_owned(), remote_run.to_owned());
        }
        self.master_locked(server)
    }

    /// The server's pinned host key as `<key-type> <base64>` (matching `SshExit::host_key`).
    pub fn pinned_raw_host_key(&self, id: &ServerId) -> std::result::Result<Option<String>, AdapterError> {
        Ok(pinned_raw(&(self.known_hosts)(id))?)
    }

    fn private_dirs(&self, id: &ServerId) -> io::Result<()> {
        run_dir::private_dirs(&self.run, &(self.known_hosts)(id))
    }
}

impl RemoteHost for SshRemote {
    fn own_keys(&self) -> Result<Vec<KeyName>> {
        Ok(keygen::own_keys(&self.home))
    }

    fn own_public_key(&self, name: &KeyName) -> Result<String> {
        keygen::own_public_key(&self.home, name)
    }

    fn own_key_infos(&self) -> Result<Vec<anclav_app::OwnKeyInfo>> {
        Ok(keygen::own_key_infos(&self.home))
    }

    fn new_key(&self) -> Result<NewKey> {
        keygen::new_key()
    }

    fn connect(&self, server: &Server, secrets: &ServerSecrets) -> Result<()> {
        let gate = self.gate(&server.id);
        let _guard = gate.lock().unwrap_or_else(PoisonError::into_inner);
        self.private_dirs(&server.id)?;
        let route = server.route.clone().join(secrets.route.clone())?;
        let paths = self.paths(server, !matches!(route, Exit::System));
        run_dir::check_control_path(&paths.control)?;
        run_dir::check_socket_path(&paths.agent)?;
        if let Some(r) = &paths.route {
            run_dir::check_socket_path(r)?;
        }
        self.ensure_relay(server, &route)?;
        {
            let mut all = self.lock();
            let open = all.entry(server.id.clone()).or_default();
            if let (ServerKey::Keychain(public), None) = (&server.key, &open.agent) {
                let key = secrets
                    .key
                    .as_ref()
                    .ok_or("the server's key is not in the Keychain")?;
                std::fs::write(&paths.public, format!("{}\n", public.as_str()))?;
                open.agent = Some(Agent::start(&paths.agent, key)?);
            }
            // Asked for now (a check, a start): not held back by the back-off.
            open.link.try_now();
        }
        self.master_locked(server)
    }

    fn exec(&self, server: &Server, command: &str, stdin: &[u8], limit: Duration) -> Result<Ran> {
        self.master(server)?;
        let wrapped = bounded::on_server(&remote(command), limit)?;
        let child = self
            .call(server, &[])
            .command()
            .arg(wrapped)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let input = zeroize::Zeroizing::new(stdin.to_vec());
        Ok(ran(bounded::finish_on_server(child, limit, input)?))
    }

    fn upload(
        &self,
        server: &Server,
        local: &Path,
        remote_path: &str,
        sha256: &str,
        sent: &mut dyn FnMut(u64),
    ) -> Result<()> {
        plain_remote(remote_path)?;
        if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("not a sha256".into());
        }
        self.master(server)?;
        let part = format!("{remote_path}.part");
        let script = format!(
            "sh -c 'umask 077; cat > {part} && s=$( (sha256sum || shasum -a 256) < {part} | cut -d\" \" -f1) \
             && [ \"$s\" = {sha256} ] && mv {part} {remote_path} || {{ rm -f {part}; exit 3; }}'"
        );
        let mut file = std::fs::File::open(local)?;
        let size = file.metadata()?.len();
        let child = self
            .call(server, &[])
            .command()
            .arg(remote(&script))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()?;
        let feed: bounded::Feed = Box::new(move |input, told| send(&mut file, input, told));
        let out = bounded::finish(child, upload_limits(size), feed, sent)?;
        match out.status.code() {
            Some(0) => Ok(()),
            Some(3) => Err(format!("{remote_path}: the copy on the server differs; removed").into()),
            _ => Err(format!("upload: {}", String::from_utf8_lossy(&out.stderr).trim()).into()),
        }
    }

    fn forward(&self, server: &Server, local: &Path, remote_path: &str) -> Result<()> {
        plain_remote(remote_path)?;
        run_dir::check_socket_path(local)?;
        let gate = self.gate(&server.id);
        let _guard = gate.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(open) = self.lock().get_mut(&server.id) {
            open.link.want(local.to_owned(), remote_path.to_owned());
        }
        self.master_locked(server)
    }

    /// Closes the server's connection, and those of the servers reached
    /// through it, so none of them reconnects the way it no longer goes.
    fn disconnect(&self, id: &ServerId) -> Result<()> {
        let through = {
            let gate = self.gate(id);
            let _guard = gate.lock().unwrap_or_else(PoisonError::into_inner);
            self.exit_master(id);
            if let Some(open) = self.lock().remove(id) {
                for (local, _) in open.link.forwards {
                    let _ = agent::remove(&local);
                }
            }
            agent::remove(&self.run.join(format!("s-{id}.pub")))?;
            self.going_through(id)
        };
        // Outside this server's gate: theirs are taken one by one.
        for other in through {
            self.disconnect(&other)?;
        }
        Ok(())
    }

    fn host_key(&self, id: &ServerId) -> Result<Option<HostKey>> {
        Ok(host_key::pinned(&(self.known_hosts)(id))?)
    }

    fn login_once(
        &self,
        server: &Server,
        secrets: &ServerSecrets,
        login: OnceLogin<'_>,
        command: &str,
        stdin: &[u8],
        limit: Duration,
    ) -> Result<Ran> {
        SshRemote::login_once(self, server, secrets, login, command, stdin, limit)
    }

    fn forget_host_key(&self, id: &ServerId) -> Result<()> {
        let gate = self.gate(id);
        let _guard = gate.lock().unwrap_or_else(PoisonError::into_inner);
        agent::remove(&(self.known_hosts)(id))?;
        Ok(())
    }
}
