//! A machine's server link at work (ADR 0034, 0035), in its own process: a
//! relay on the link's socket that reaches the server the way it is kept now
//! (directly too), and for an entry link the entry's `ssh -N -D` through it.
//! It holds only the secrets it was given at its start. It ends when its
//! machine ends, and when the server's way (or the way of the server it goes
//! through) changes: then the starter makes a new link with the new way's
//! secrets, and nothing goes on the old way meanwhile.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anclav_app::{AdapterError, ServerStore, ServerVault};
use anclav_domain::{PublicExit, Server, ServerId, ServerSecrets};
use anclav_vmm_protocol::server_link::{LinkRole, machine_runs};

use crate::entry::{end_entry_ssh, run_entry_ssh};
use crate::{Result, SshRemote};

/// How often the link looks at its machine and at the server's way.
const WATCH: Duration = Duration::from_secs(1);

/// The secrets a link was given at its start: never more, never read again.
#[derive(Clone, Default)]
pub struct GivenSecrets(Arc<BTreeMap<String, ServerSecrets>>);

impl GivenSecrets {
    pub fn new(given: BTreeMap<String, ServerSecrets>) -> Self {
        Self(Arc::new(given))
    }
}

impl std::fmt::Debug for GivenSecrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GivenSecrets").finish_non_exhaustive()
    }
}

impl ServerVault for GivenSecrets {
    fn get(&self, id: &ServerId) -> Result<ServerSecrets> {
        self.0
            .get(id.as_str())
            .cloned()
            .ok_or_else(|| AdapterError::from("this server link was not given that server's secrets"))
    }
    fn set(&self, _: &ServerId, _: &ServerSecrets) -> Result<()> {
        Err("a server link keeps no secrets".into())
    }
}

/// How a server is reached, as kept: what a link is made for.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Way {
    host: String,
    port: u16,
    route: PublicExit,
    via: Option<ServerId>,
}

impl Way {
    fn of(server: &Server) -> Self {
        Self {
            host: server.host.as_str().to_owned(),
            port: server.port.get(),
            route: server.route.clone(),
            via: server.via.clone(),
        }
    }
}

/// The server's way and the way of the server it goes through.
fn ways(servers: &[Server], id: &ServerId) -> Option<(Way, Option<Way>)> {
    let server = servers.iter().find(|s| &s.id == id)?;
    let through = match &server.via {
        Some(via) => Some(Way::of(servers.iter().find(|s| &s.id == via)?)),
        None => None,
    };
    Some((Way::of(server), through))
}

/// Runs `run_dir`'s link for `role` to `server` until its machine ends or
/// the way changes; `alive` says whether the machine still runs.
pub fn serve_link<S, V>(
    remote: &Arc<SshRemote>,
    servers: S,
    secrets: V,
    run_dir: &Path,
    server: &ServerId,
    role: LinkRole,
    alive: &dyn Fn() -> bool,
) -> Result<()>
where
    S: ServerStore + Send + Sync + 'static,
    V: ServerVault + Send + Sync + 'static,
{
    let all = servers.list()?;
    let made_for = ways(&all, server).ok_or("the server is not kept any more")?;
    let kept = all
        .iter()
        .find(|s| &s.id == server)
        .ok_or("the server is not kept any more")?;
    let socket = run_dir.join(role.socket());
    let relay = remote.link_relay(kept, &secrets.get(server)?, &socket)?;
    let (servers, secrets) = (Arc::new(servers), Arc::new(secrets));
    let res = if role == LinkRole::Entry {
        run_entry_ssh(
            Arc::clone(remote),
            Arc::clone(&servers),
            secrets,
            run_dir,
            server,
            &socket,
        )
    } else {
        Ok(())
    };
    if res.is_ok() {
        while alive() {
            std::thread::sleep(WATCH);
            let now = servers.list().ok().and_then(|all| ways(&all, server));
            if now.as_ref() != Some(&made_for) {
                break;
            }
        }
    }
    cleanup_link(
        remote,
        run_dir,
        role,
        made_for.0.via.as_ref(),
        relay,
        res.is_ok(),
    );
    res
}

fn cleanup_link(
    remote: &SshRemote,
    run_dir: &Path,
    role: LinkRole,
    via: Option<&ServerId>,
    mut relay: crate::route::Relay,
    clean_entry: bool,
) {
    // A newer link of the machine may have taken the folder's files over.
    let own = still_ours(run_dir, role);
    if role == LinkRole::Entry && clean_entry && own {
        end_entry_ssh(run_dir);
    }
    if !own {
        relay.replaced();
    }
    // Ends every connection it carried.
    drop(relay);
    if let Some(via) = via {
        let _ = anclav_app::RemoteHost::disconnect(remote, via);
    }
    if own {
        let _ = std::fs::remove_file(run_dir.join(role.pid_file()));
    }
}

/// Whether the folder's PID file for `role` still names this process.
fn still_ours(run_dir: &Path, role: LinkRole) -> bool {
    std::fs::read_to_string(run_dir.join(role.pid_file()))
        .is_ok_and(|pid| pid.trim() == std::process::id().to_string())
}

/// The longest a link waits for its machine to appear while its starter is
/// still at the start (an encrypted disk, a long provisioning).
const START_LIMIT: Duration = Duration::from_secs(30 * 60);

/// Whether `run_dir`'s machine still runs, for a link started at `since` by
/// process `starter`: before its VMM holds the folder, the start is under way
/// as long as its starter is (`starter > 1`, so PID 1 / subreaper reparenting
/// never keeps an orphan link alive).
pub fn machine_alive(run_dir: &Path, since: Instant, starter: u32, seen: &std::cell::Cell<bool>) -> bool {
    if machine_runs(run_dir) {
        seen.set(true);
        return true;
    }
    !seen.get()
        && starter > 1
        && std::os::unix::process::parent_id() == starter
        && since.elapsed() < START_LIMIT
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests fail by panicking")]
mod tests {
    use std::cell::Cell;
    use std::path::PathBuf;

    use anclav_domain::{PublicKey, SSH_PORT, ServerHost, ServerKey, ServerName, ServerUser};

    use super::*;
    use crate::machines::fakes::{EmptyVault, OneServer};
    use crate::route::{Relay, RouteDialer, RouteKey};

    fn keychain_server(id: &str) -> Server {
        Server::new(
            ServerId::try_from(id).unwrap(),
            ServerName::try_from("hop").unwrap(),
            ServerHost::try_from("203.0.113.10").unwrap(),
            SSH_PORT,
            ServerUser::try_from("anclav").unwrap(),
            ServerKey::Keychain(PublicKey::try_from("ssh-ed25519 AAAA").unwrap()),
        )
    }

    #[test]
    fn serve_link_cleans_up_pid_and_relay_when_entry_ssh_fails() {
        let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
        let run_dir = dir.path().join("r");
        std::fs::create_dir_all(&run_dir).unwrap();
        let kh = dir.path().to_path_buf();
        let remote = Arc::new(SshRemote::new(
            PathBuf::from("/bin/false"),
            dir.path().join("s"),
            dir.path().to_path_buf(),
            move |id| kh.join(format!("{id}.kh")),
        ));
        let server = keychain_server("0123456789abcdef");

        // Own PID file is removed and relay socket is cleaned up on run_entry_ssh error.
        let pid_path = run_dir.join(LinkRole::Entry.pid_file());
        std::fs::write(&pid_path, std::process::id().to_string()).unwrap();
        let err = serve_link(
            &remote,
            OneServer(server.clone()),
            EmptyVault,
            &run_dir,
            &server.id,
            LinkRole::Entry,
            &|| true,
        )
        .unwrap_err();
        assert!(err.to_string().contains("Keychain"), "{err}");
        assert!(!pid_path.exists(), "own entry-link.pid must be removed on error");
        assert!(
            !run_dir.join(LinkRole::Entry.socket()).exists(),
            "entry-link.sock must be removed when relay drops"
        );

        // A newer link's PID file is left untouched when ours was replaced.
        std::fs::write(&pid_path, "999999999").unwrap();
        assert!(
            serve_link(
                &remote,
                OneServer(server.clone()),
                EmptyVault,
                &run_dir,
                &server.id,
                LinkRole::Entry,
                &|| true,
            )
            .is_err()
        );
        assert!(pid_path.exists(), "foreign entry-link.pid must not be removed");
    }

    #[test]
    fn cleanup_link_disconnects_via_server_and_removes_pid_on_error() {
        let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
        let run_dir = dir.path().join("r");
        std::fs::create_dir_all(&run_dir).unwrap();
        let kh = dir.path().to_path_buf();
        let remote = SshRemote::new(
            PathBuf::from("/bin/false"),
            dir.path().join("s"),
            dir.path().to_path_buf(),
            move |id| kh.join(format!("{id}.kh")),
        );
        let via_id = ServerId::try_from("00000000000000bb").unwrap();
        remote.lock().entry(via_id.clone()).or_default();
        let sock = run_dir.join(LinkRole::Entry.socket());
        let relay = Relay::start(&sock, RouteKey::Direct, RouteDialer::Direct, "203.0.113.10", 22).unwrap();
        let pid_path = run_dir.join(LinkRole::Entry.pid_file());
        std::fs::write(&pid_path, std::process::id().to_string()).unwrap();

        cleanup_link(&remote, &run_dir, LinkRole::Entry, Some(&via_id), relay, false);

        assert!(remote.lock().get(&via_id).is_none(), "via server must be disconnected");
        assert!(!pid_path.exists(), "entry-link.pid must be removed");
        assert!(!sock.exists(), "entry-link.sock must be removed");
    }

    #[test]
    fn machine_alive_rejects_pid_one_and_mismatched_starter() {
        let dir = tempfile::tempdir().unwrap();
        let now = Instant::now();
        let seen = Cell::new(false);
        assert!(
            !machine_alive(dir.path(), now, 0, &seen),
            "pid 0 is never a starter"
        );
        assert!(
            !machine_alive(dir.path(), now, 1, &seen),
            "pid 1 is never a starter"
        );
        let ppid = std::os::unix::process::parent_id();
        let other = ppid.saturating_add(1).max(2);
        assert!(
            !machine_alive(dir.path(), now, other, &seen),
            "reparented link whose parent differs from starter exits"
        );
        if ppid > 1 {
            assert!(
                machine_alive(dir.path(), now, ppid, &seen),
                "live starter keeps link alive while VMM starts"
            );
            seen.set(true);
            assert!(
                !machine_alive(dir.path(), now, ppid, &seen),
                "once VMM was seen and stopped, starter no longer keeps link alive"
            );
        }
    }
}
