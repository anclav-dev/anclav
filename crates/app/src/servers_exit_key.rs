//! A saved server as an SSH proxy exit (ADR 0034): the exit gets a key made for
//! it and allowed on that server for tunnels only, never the server's login key.
//! A profile's exit secrets go wherever its machine runs (another server, for a
//! profile placed there), and an `authorized_keys` line that forwards forwards
//! everything its user may reach, Unix sockets included. So the key belongs to
//! a user made for tunnels alone wherever the server lets root's commands run;
//! where it does not, the login user's restricted key serves profiles on this
//! computer only.

use std::time::Duration;

use anclav_domain::{
    EXIT_KEY_PROBE, Exit, ExitKeyHolder, ExitKeyProbe, PROBE_LIMIT, PrivateKey, RootBy, Server, ServerId,
    SshExit, TUNNEL_USER, exit_key_line, exit_key_public, install_exit_key_script, remove_exit_key_script,
    tunnel_key_script,
};

use crate::error::{AppError, StepExt};
use crate::ports::{ProfileStore, Ran, RemoteHost, ServerStore, ServerVault};
use crate::servers::ServersService;

/// Allowing or removing an exit's key there (a user made, `authorized_keys`
/// rewritten), as long as the dedicated user's setup may take.
const EXIT_KEY_LIMIT: Duration = Duration::from_secs(2 * 60);

/// Where the machine of the profile an exit is for runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitFor {
    /// On this computer: the exit's key never leaves it.
    ThisComputer,
    /// On a server: the exit's key goes there.
    Server,
}

/// An exit's key and the user it signs in as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExitKey {
    pub user: String,
    pub key: PrivateKey,
}

impl<P: ProfileStore, S: ServerStore, R: RemoteHost, K: ServerVault> ServersService<'_, P, S, R, K> {
    /// The key of an SSH exit through server `id` for a profile whose machine
    /// runs as `exit_for` says. `current`: the profile's exit now; one through
    /// this server whose key may serve again is kept, so saving the exit again
    /// adds nothing on the server. Otherwise a new key is made and allowed
    /// there: for the tunnel-only user when root's commands run there, else
    /// for the login user, which a profile on a server is refused.
    pub fn exit_key(&self, id: &ServerId, exit_for: ExitFor, current: &Exit) -> Result<ExitKey, AppError> {
        let server = self.get(id)?;
        if let Some(kept) = reusable(&server, exit_for, current) {
            return Ok(kept);
        }
        let secrets = self.vault.get(id).step("read the server's secrets")?;
        self.remote
            .connect(&server, &secrets)
            .step("connect to the server")?;
        let probed = self
            .remote
            .exec(&server, EXIT_KEY_PROBE, &[], PROBE_LIMIT)
            .step("ask the server how to allow the exit's key")?;
        let probe = ExitKeyProbe::parse(&String::from_utf8_lossy(&probed.stdout));
        if probe.root.is_none() && exit_for == ExitFor::Server {
            return Err(AppError::ExitKeyStaysHere {
                server: server.name.to_string(),
            });
        }
        let made = self.remote.new_key().step("make the exit's key")?;
        let public = made.public.as_str();
        let (user, command, stdin) = if let Some(root) = probe.root {
            let line = exit_key_line(public, ExitKeyHolder::Tunnel, probe.openssh)?;
            (
                TUNNEL_USER.to_owned(),
                as_root(root, tunnel_key_script()),
                format!("add\n{public}\n{line}\n"),
            )
        } else {
            let line = exit_key_line(public, ExitKeyHolder::Login, probe.openssh)?;
            let command = format!("sh -c '{}'", install_exit_key_script());
            (server.user.to_string(), command, format!("{line}\n"))
        };
        let ran = self
            .remote
            .exec(&server, &command, stdin.as_bytes(), EXIT_KEY_LIMIT)
            .step("allow the exit's key on the server")?;
        refused(&server, "allowing the exit's key", &ran)?;
        Ok(ExitKey {
            user,
            key: made.private,
        })
    }

    /// Takes the line of `old`'s key off its saved server once the profile's
    /// exit is `new` and no longer uses that key; nothing when `old` is no exit
    /// through a saved server. Best kept going: a server out of reach keeps the
    /// line until the person removes it.
    pub fn retire_exit_key(&self, old: &Exit, new: &Exit) -> Result<(), AppError> {
        let Exit::Ssh(old) = old else {
            return Ok(());
        };
        if old.jump.is_some() || matches!(new, Exit::Ssh(n) if n.private_key == old.private_key) {
            return Ok(());
        }
        let servers = self.list()?;
        let server = match &old.server {
            Some(sid) => servers.iter().find(|s| &s.id == sid),
            None => crate::ssh_exit_link::kept_for(
                &servers,
                &old.host,
                old.port,
                Some(&old.fingerprint()),
                |sid| self.remote.host_key(sid).ok().flatten().map(|k| k.fingerprint),
            ),
        };
        let Some(server) = server else {
            return Ok(());
        };
        let Some(public) = exit_key_public(&old.private_key) else {
            return Ok(());
        };
        let tunnel = old.user == TUNNEL_USER;
        if !tunnel && old.user != server.user.as_str() {
            return Ok(());
        }
        let secrets = self.vault.get(&server.id).step("read the server's secrets")?;
        self.remote
            .connect(server, &secrets)
            .step("connect to the server")?;
        let (command, stdin) = if tunnel {
            let probed = self
                .remote
                .exec(server, EXIT_KEY_PROBE, &[], PROBE_LIMIT)
                .step("ask the server how to remove the exit's key")?;
            let Some(root) = ExitKeyProbe::parse(&String::from_utf8_lossy(&probed.stdout)).root else {
                return Ok(());
            };
            (as_root(root, tunnel_key_script()), format!("remove\n{public}\n"))
        } else {
            (
                format!("sh -c '{}'", remove_exit_key_script()),
                format!("{public}\n"),
            )
        };
        let ran = self
            .remote
            .exec(server, &command, stdin.as_bytes(), EXIT_KEY_LIMIT)
            .step("remove the exit's old key on the server")?;
        refused(server, "removing the exit's old key", &ran)
    }
}

/// The current exit's key when it goes through `server` and may serve a
/// profile whose machine runs as `exit_for` says.
fn reusable(server: &Server, exit_for: ExitFor, current: &Exit) -> Option<ExitKey> {
    let Exit::Ssh(ssh) = current else {
        return None;
    };
    let holder_ok =
        ssh.user == TUNNEL_USER || (ssh.user == server.user.as_str() && exit_for == ExitFor::ThisComputer);
    (ssh.jump.is_none() && same_endpoint(server, ssh) && holder_ok && ssh.passphrase.is_none()).then(|| {
        ExitKey {
            user: ssh.user.clone(),
            key: PrivateKey(ssh.private_key.clone()),
        }
    })
}

fn same_endpoint(server: &Server, ssh: &SshExit) -> bool {
    ssh.host.eq_ignore_ascii_case(server.host.as_str()) && ssh.port == server.port.get()
}

/// `script` as root: directly when the login is root, else through `sudo -n`.
fn as_root(root: RootBy, script: &str) -> String {
    match root {
        RootBy::Login => format!("sh -c '{script}'"),
        RootBy::Sudo => format!("sudo -n sh -c '{script}'"),
    }
}

/// The server's refusal of `step`, in its words.
fn refused(server: &Server, step: &'static str, ran: &Ran) -> Result<(), AppError> {
    if ran.code == Some(0) {
        return Ok(());
    }
    let said = match ran.stderr.trim() {
        "" => match ran.code {
            Some(code) => format!("it ended with code {code}"),
            None => "it was stopped by a signal".to_owned(),
        },
        words => words.to_owned(),
    };
    Err(AppError::ServerPartFailed {
        server: server.name.to_string(),
        step,
        said,
    })
}

#[cfg(test)]
#[path = "servers_exit_key_tests.rs"]
mod tests;
