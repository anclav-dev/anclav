//! SSH server entry hop (ADR 0029): a hardened `ssh -N -D <run_dir/entry-ssh.sock>`
//! so `anclav-net` can route exit proxy connections through the user's SSH server
//! via `Entry::UnixSocks5`. It runs in the machine's entry link (ADR 0034), which
//! reaches the server the way it is kept and lives as long as the machine: the
//! `ssh` connects only through the link's socket, never to the server directly.

use std::ffi::OsString;
use std::fs;
use std::net::{IpAddr, ToSocketAddrs};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anclav_app::{EntryTunnel, ServerStore, ServerVault, SshEntry};
use anclav_domain::{ProfileId, Server, ServerId, SshExit};
use anclav_vmm_protocol::server_link::{ENTRY_LINK_SOCKET, LinkRole};
use anclav_vmm_protocol::{ENTRY_SSH_LOG, ENTRY_SSH_PID, ENTRY_SSH_SOCKET, cleanup_entry_ssh};

use crate::command::{Call, Paths, call};
use crate::entry_files::{ensure_private_dir, spawn_for_the_machine, write_private_file};
use crate::entry_supervise::{LINK_PACE, Launched, Ticket, begin, end, supervise};
use crate::link::{end_link, link_secrets, links_reaching, start_link};
use crate::run_dir::check_socket_path;
use crate::{Result, SshRemote};

/// How long to wait for a direct `ssh -N -D <socket>` to bind and listen.
const ENTRY_START_TIMEOUT: Duration = Duration::from_secs(15);
/// How long to wait for a routed `ssh -N -D <socket>` (`ROUTED_CONNECT_TIMEOUT_S` + 5 s slack).
const ROUTED_ENTRY_START_TIMEOUT: Duration = Duration::from_secs(50);
const POLL: Duration = Duration::from_millis(25);

fn entry_start_timeout(server: &Server) -> Duration {
    if server.routed() {
        ROUTED_ENTRY_START_TIMEOUT
    } else {
        ENTRY_START_TIMEOUT
    }
}

/// Builds the hardened `ssh -N -D <socket>` invocation reusing [`crate::command::call`].
/// Disables ControlMaster/ControlPath so this child owns the dynamic forward lifecycle.
pub fn entry_call(
    server: &Server,
    paths: &Paths,
    pipe: &Path,
    own_agent: Option<&OsString>,
    socket: &Path,
) -> Call {
    let mut standalone = paths.clone();
    standalone.control = PathBuf::new();
    let sock = socket.to_string_lossy().into_owned();
    call(
        server,
        &standalone,
        pipe,
        own_agent,
        &["-N", "-o", "ExitOnForwardFailure=yes", "-D", &sock],
    )
}

/// Where `ssh` reaches `server`, when that is known here: its address, or what the
/// host's resolver gives for its name (as `ssh` asks it). A server with a route of
/// its own is reached through that route, which resolves the name: nothing is
/// asked here then (ADR 0035).
fn server_addresses(server: &Server) -> Vec<IpAddr> {
    if let Ok(ip) = server.host.as_str().parse::<IpAddr>() {
        return vec![ip];
    }
    if server.routed() {
        return Vec::new();
    }
    (server.host.as_str(), server.port.get())
        .to_socket_addrs()
        .map(|found| found.map(|a| a.ip()).collect())
        .unwrap_or_default()
}

/// Adapter implementing [`EntryTunnel`]: the machines' server links.
pub struct SshEntryTunnel<S, V> {
    remote: Arc<SshRemote>,
    servers: Arc<S>,
    vault: Arc<V>,
    run_dir: Box<dyn Fn(&ProfileId) -> PathBuf + Send + Sync>,
    /// Where every machine's run folder is (its links found there).
    runs: PathBuf,
}

impl<S, V> std::fmt::Debug for SshEntryTunnel<S, V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SshEntryTunnel").finish_non_exhaustive()
    }
}

impl<S: ServerStore, V: ServerVault> SshEntryTunnel<S, V> {
    pub fn new(
        remote: Arc<SshRemote>,
        servers: S,
        vault: V,
        runs: PathBuf,
        run_dir: impl Fn(&ProfileId) -> PathBuf + Send + Sync + 'static,
    ) -> Self {
        Self {
            remote,
            servers: Arc::new(servers),
            vault: Arc::new(vault),
            run_dir: Box::new(run_dir),
            runs,
        }
    }

    fn server(&self, id: &ServerId) -> Result<Server> {
        Ok(self
            .servers
            .list()?
            .into_iter()
            .find(|s| &s.id == id)
            .ok_or_else(|| format!("server {id} is not kept any more"))?)
    }

    /// Starts `dir`'s link for `role` to `server`, with its secrets.
    fn link(&self, dir: &Path, server: &Server, role: LinkRole) -> Result<()> {
        let secrets = link_secrets(&*self.servers, &*self.vault, server)?;
        start_link(self.remote.pipe(), dir, &server.id, role, &secrets)
    }
}

/// How long a new entry link may take until its `ssh -N -D` answers (a route
/// through Tor bootstraps first).
const ENTRY_LINK_READY: Duration = Duration::from_secs(90);

/// Everything one start of the entry's `ssh` needs, in the entry link; its
/// supervisor keeps it to start `ssh` again.
struct Launch<S, V> {
    remote: Arc<SshRemote>,
    servers: Arc<S>,
    vault: Arc<V>,
    server_id: ServerId,
    dir: PathBuf,
    socket: PathBuf,
    /// The link's socket: the only way `ssh` reaches the server.
    link: PathBuf,
}

impl<S: ServerStore, V: ServerVault> Launch<S, V> {
    fn server(&self) -> Result<Server> {
        Ok(self
            .servers
            .list()?
            .into_iter()
            .find(|s| s.id == self.server_id)
            .ok_or_else(|| format!("entry SSH server {} not found", self.server_id))?)
    }

    /// One start: `ssh -N -D` up and answering on the socket. `pid` is told the
    /// PID it got (also written to the PID file) whether it came up or not. Nothing
    /// in the run folder is touched once `ticket` lapsed (a newer start owns it).
    fn launch(&self, ticket: &Ticket, pid: &mut Option<u32>) -> Result<Child> {
        let lapsed = || -> Result<Child> { Err("the SSH entry tunnel was started again".into()) };
        let server = self.server()?;
        let secrets = self.vault.get(&self.server_id)?;
        let mut paths = self.remote.prepare_link_login(&server, &secrets, &self.link)?;
        if !ticket.live() {
            return lapsed();
        }
        let _staged_key = crate::own_key_stage::stage_paths_own_key(&mut paths, &self.dir);
        // A socket the last `ssh` left would make the new one fail to listen.
        let _ = fs::remove_file(&self.socket);
        let own_agent = std::env::var_os("SSH_AUTH_SOCK");
        let cmd = entry_call(
            &server,
            &paths,
            self.remote.pipe(),
            own_agent.as_ref(),
            &self.socket,
        );
        let log = self.dir.join(ENTRY_SSH_LOG);
        let mut child = spawn_for_the_machine(cmd.command(), &log)?;
        *pid = Some(child.id());
        if !ticket.live() {
            let _ = child.kill();
            let _ = child.wait();
            return lapsed();
        }
        if let Err(e) = write_private_file(&self.dir.join(ENTRY_SSH_PID), child.id().to_string().as_bytes()) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e.into());
        }
        let timeout = entry_start_timeout(&server);
        let started = Instant::now();
        while started.elapsed() < timeout && ticket.live() {
            if let Some(status) = child.try_wait()? {
                let err = fs::read_to_string(&log).unwrap_or_default();
                let msg = err.trim();
                let detail = if msg.is_empty() {
                    format!("ssh entry exited ({status})")
                } else {
                    msg.to_owned()
                };
                return Err(format!("SSH entry tunnel failed: {detail}").into());
            }
            if self.socket.exists() && UnixStream::connect(&self.socket).is_ok() {
                // Watched (and waited for) by the supervisor while this process
                // lives; it runs on without it.
                return Ok(child);
            }
            std::thread::sleep(POLL);
        }
        let _ = child.kill();
        let _ = child.wait();
        if !ticket.live() {
            return lapsed();
        }
        Err("SSH entry tunnel timed out waiting for SOCKS5 socket".into())
    }
}

/// Starts the entry's `ssh -N -D` in `dir` through the link socket `link` and
/// keeps it running (started again when it drops) while the machine runs: the
/// entry link's own work, in the link's process.
pub(crate) fn run_entry_ssh<S, V>(
    remote: Arc<SshRemote>,
    servers: Arc<S>,
    vault: Arc<V>,
    dir: &Path,
    server_id: &ServerId,
    link: &Path,
) -> Result<()>
where
    S: ServerStore + Send + Sync + 'static,
    V: ServerVault + Send + Sync + 'static,
{
    ensure_private_dir(dir)?;
    let socket = dir.join(ENTRY_SSH_SOCKET);
    check_socket_path(&socket)?;
    let ticket = begin(dir);
    cleanup_entry_ssh(dir);
    let launch = Launch {
        remote,
        servers,
        vault,
        server_id: server_id.clone(),
        dir: dir.to_owned(),
        socket,
        link: link.to_owned(),
    };
    let child = match launch.launch(&ticket, &mut None) {
        Ok(child) => child,
        Err(e) => {
            end(dir);
            cleanup_entry_ssh(dir);
            return Err(e);
        }
    };
    let watched = supervise(dir.to_owned(), child, LINK_PACE, ticket, move |ticket| {
        let mut pid = None;
        match launch.launch(ticket, &mut pid) {
            Ok(child) => Launched::Up(child),
            Err(_) => Launched::Down { pid },
        }
    });
    if let Err(e) = watched {
        end(dir);
        cleanup_entry_ssh(dir);
        return Err(e.into());
    }
    Ok(())
}

/// Ends the entry's `ssh` of `dir` and its supervisor (the link ends).
pub(crate) fn end_entry_ssh(dir: &Path) {
    end(dir);
    cleanup_entry_ssh(dir);
}

fn wait_answering(socket: &Path, dir: &Path) -> Result<()> {
    let started = Instant::now();
    while started.elapsed() < ENTRY_LINK_READY {
        if socket.exists() && UnixStream::connect(socket).is_ok() {
            return Ok(());
        }
        if anclav_vmm_protocol::server_link::link_pid(dir, LinkRole::Entry).is_none() {
            break;
        }
        std::thread::sleep(POLL);
    }
    let read_nonempty = |name: &str| {
        fs::read_to_string(dir.join(name))
            .ok()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
    };
    let said = read_nonempty(ENTRY_SSH_LOG)
        .or_else(|| read_nonempty(LinkRole::Entry.log_file()))
        .unwrap_or_default();
    Err(if said.is_empty() {
        "SSH entry tunnel timed out waiting for SOCKS5 socket".to_owned()
    } else {
        format!("SSH entry tunnel failed: {said}")
    }
    .into())
}

impl<S, V> EntryTunnel for SshEntryTunnel<S, V>
where
    S: ServerStore + Send + Sync + 'static,
    V: ServerVault + Send + Sync + 'static,
{
    fn start_ssh_entry(&self, profile: &ProfileId, server_id: &ServerId) -> Result<SshEntry> {
        let dir = (self.run_dir)(profile);
        ensure_private_dir(&dir)?;
        let socket = dir.join(ENTRY_SSH_SOCKET);
        check_socket_path(&socket)?;
        check_socket_path(&dir.join(ENTRY_LINK_SOCKET))?;
        let server = self.server(server_id)?;
        cleanup_entry_ssh(&dir);
        self.link(&dir, &server, LinkRole::Entry)?;
        if let Err(e) = wait_answering(&socket, &dir) {
            end_link(&dir, LinkRole::Entry);
            cleanup_entry_ssh(&dir);
            return Err(e);
        }
        Ok(SshEntry {
            socket,
            server: server_addresses(&server),
        })
    }

    fn stop_ssh_entry(&self, profile: &ProfileId) -> Result<()> {
        let dir = (self.run_dir)(profile);
        end_link(&dir, LinkRole::Entry);
        cleanup_entry_ssh(&dir);
        Ok(())
    }

    fn start_exit_link(&self, profile: &ProfileId, exit: &mut SshExit) -> Result<bool> {
        let all = self.servers.list()?;
        if let Some(jump) = &exit.jump {
            exit.validate()?;
            if anclav_app::routed_at(&all, &jump.host, jump.port).is_some() {
                return Err("the SSH jump host requires a saved server route".into());
            }
            return Ok(false);
        }
        let server = if let Some(id) = &exit.server {
            all.iter()
                .find(|s| &s.id == id)
                .ok_or("the server this SSH exit goes to is not kept any more")?
        } else {
            let pinned = |id: &ServerId| {
                anclav_app::RemoteHost::host_key(&*self.remote, id)
                    .ok()
                    .flatten()
                    .map(|k| k.fingerprint)
            };
            let Some(found) =
                anclav_app::kept_for(&all, &exit.host, exit.port, Some(&exit.fingerprint()), pinned)
            else {
                return Ok(false);
            };
            found
        };
        exit.server = Some(server.id.clone());
        let dir = (self.run_dir)(profile);
        check_socket_path(&dir.join(LinkRole::Exit.socket()))?;
        self.link(&dir, server, LinkRole::Exit)?;
        Ok(true)
    }

    fn stop_exit_link(&self, profile: &ProfileId) -> Result<()> {
        end_link(&(self.run_dir)(profile), LinkRole::Exit);
        Ok(())
    }

    fn relink(&self, server: &ServerId) -> Result<()> {
        let all = self.servers.list()?;
        let mut failed = None;
        for (dir, role, reached) in links_reaching(&self.runs, &all, server) {
            if let Err(e) = self.link(&dir, &reached, role) {
                // The old link ended: that machine reaches nothing until its
                // way works again (fail closed), and says why on its next use.
                end_link(&dir, role);
                failed = Some(e);
            }
        }
        failed.map_or(Ok(()), Err)
    }
}

#[cfg(test)]
#[path = "entry_tests.rs"]
mod tests;
