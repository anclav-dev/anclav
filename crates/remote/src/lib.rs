//! The person's servers over the system's OpenSSH (ADR 0019): one connection per
//! server (`ControlMaster`), shared by every command, upload and forwarded
//! socket; a key the app made reaches ssh through a private agent; a server with
//! a route is reached only through it.

mod agent;
mod command;
mod entry;
mod host_key;
mod keygen;
mod machine_direct;
mod machine_files;
mod machine_runtime;
mod machines;
mod machines_status;
mod master;
mod parts;
mod reconnect;
mod route;
mod run_dir;
mod sync;
mod vault_dial;
mod vault_journal;
mod vault_proxy;

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};

use anclav_app::{AdapterError, HostKey, NewKey, Ran, RemoteHost};
use anclav_domain::{Exit, KeyName, PublicExit, Server, ServerId, ServerKey, ServerSecrets};

use crate::agent::Agent;
use crate::command::{Call, Paths, call, plain_remote, ran, remote, send};
use crate::reconnect::Link;
use crate::route::Relay;

pub use command::Call as SshCall;
pub use entry::{SshEntryTunnel, entry_call};
pub use host_key::pinned_raw;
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
}

/// Where a server's host key is pinned (the store's place for it).
type KnownHosts = Box<dyn Fn(&ServerId) -> PathBuf + Send + Sync>;

pub struct SshRemote {
    /// Joins ssh to a route's socket: `<pipe> proxy <socket>` (the command line).
    pipe: PathBuf,
    /// The app's private run folder (0700), for sockets.
    run: PathBuf,
    /// The person's home, for their keys in `~/.ssh`.
    home: PathBuf,
    /// Where each server's host key is pinned, in the app's data.
    known_hosts: KnownHosts,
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
        Self {
            pipe,
            run,
            home,
            known_hosts: Box::new(known_hosts),
            open: Mutex::default(),
            gates: Mutex::default(),
        }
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
    pub fn call(&self, server: &Server, extra: &[&str]) -> Call {
        let routed = !matches!(server.route, PublicExit::System);
        let own_agent: Option<OsString> = std::env::var_os("SSH_AUTH_SOCK");
        call(
            server,
            &self.paths(server, routed),
            &self.pipe,
            own_agent.as_ref(),
            extra,
        )
    }

    pub(crate) fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<ServerId, Open>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The route's relay, made anew when the route changed.
    fn relay(&self, open: &mut Open, server: &Server, route: &Exit) -> Result<()> {
        if matches!(route, Exit::System) {
            open.relay = None;
            return Ok(());
        }
        if open
            .relay
            .as_ref()
            .is_some_and(|r| r.serves(route, server.host.as_str(), server.port.get()))
        {
            return Ok(());
        }
        open.relay = None;
        let socket = self.paths(server, true).route.ok_or("no route socket")?;
        open.relay = Some(Relay::start(
            &socket,
            route,
            server.host.as_str(),
            server.port.get(),
        )?);
        Ok(())
    }

    pub(crate) fn pipe(&self) -> &Path {
        &self.pipe
    }

    /// Ensures the server's private agent (for Keychain keys) and route relay (if any)
    /// are running, returning its [`Paths`] for a standalone SSH entry tunnel.
    pub(crate) fn prepare_entry(&self, server: &Server, secrets: &ServerSecrets) -> Result<Paths> {
        let gate = self.gate(&server.id);
        let _guard = gate.lock().unwrap_or_else(PoisonError::into_inner);
        self.private_dirs(&server.id)?;
        let route = server.route.clone().join(secrets.route.clone())?;
        let paths = self.paths(server, !matches!(route, Exit::System));
        run_dir::check_socket_path(&paths.agent)?;
        if let Some(r) = &paths.route {
            run_dir::check_socket_path(r)?;
        }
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
        self.relay(open, server, &route)?;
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
        use std::os::unix::fs::PermissionsExt;
        let known = (self.known_hosts)(id);
        for dir in [Some(self.run.as_path()), known.parent()].into_iter().flatten() {
            std::fs::create_dir_all(dir)?;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
        Ok(())
    }
}

impl RemoteHost for SshRemote {
    fn own_keys(&self) -> Result<Vec<KeyName>> {
        let dir = self.home.join(".ssh");
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return Ok(Vec::new());
        };
        let mut names: Vec<KeyName> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                let private = name.strip_suffix(".pub")?;
                dir.join(private)
                    .is_file()
                    .then(|| KeyName::try_from(private).ok())?
            })
            .collect();
        names.sort();
        Ok(names)
    }

    fn own_public_key(&self, name: &KeyName) -> Result<String> {
        keygen::own_public_key(&self.home, name)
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
            self.relay(open, server, &route)?;
            // Asked for now (a check, a start): not held back by the back-off.
            open.link.try_now();
        }
        self.master_locked(server)
    }

    fn exec(&self, server: &Server, command: &str, stdin: &[u8]) -> Result<Ran> {
        self.master(server)?;
        let mut child = self
            .call(server, &[])
            .command()
            .arg(remote(command))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        if let Some(mut input) = child.stdin.take()
            && let Err(e) = input.write_all(stdin)
        {
            drop(input);
            let _ = child.wait();
            return Err(e.into());
        }
        Ok(ran(child.wait_with_output()?))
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
        let mut child = self
            .call(server, &[])
            .command()
            .arg(remote(&script))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()?;
        if let Some(input) = child.stdin.take() {
            let write_res = match std::fs::File::open(local) {
                Ok(mut f) => send(&mut f, input, sent),
                Err(e) => {
                    drop(input);
                    Err(e)
                }
            };
            if let Err(e) = write_res {
                let _ = child.wait();
                return Err(e.into());
            }
        }
        let out = child.wait_with_output()?;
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

    fn disconnect(&self, id: &ServerId) -> Result<()> {
        let gate = self.gate(id);
        let _guard = gate.lock().unwrap_or_else(PoisonError::into_inner);
        let control = self.run.join(format!("s-{id}.ctl"));
        if control.exists() {
            let _ = Command::new("ssh")
                .env_clear()
                .args(["-F", "none", "-o"])
                .arg(format!("ControlPath=\"{}\"", control.display()))
                .args(["-O", "exit", "--", "server"])
                .stdin(Stdio::null())
                .output();
        }
        if let Some(open) = self.lock().remove(id) {
            for (local, _) in open.link.forwards {
                let _ = agent::remove(&local);
            }
        }
        agent::remove(&self.run.join(format!("s-{id}.pub")))?;
        Ok(())
    }

    fn host_key(&self, id: &ServerId) -> Result<Option<HostKey>> {
        Ok(host_key::pinned(&(self.known_hosts)(id))?)
    }

    fn forget_host_key(&self, id: &ServerId) -> Result<()> {
        let gate = self.gate(id);
        let _guard = gate.lock().unwrap_or_else(PoisonError::into_inner);
        agent::remove(&(self.known_hosts)(id))?;
        Ok(())
    }
}
