//! One login to a server that does not take the app's key yet, to add it (ADR
//! 0019): with the one key pair the person picked or the account's password,
//! the same way the server's connection goes (through its route, never around
//! it), and only to the host key pinned there and confirmed by the person
//! (`StrictHostKeyChecking=yes`: this login never pins one). No connection is
//! kept for it.

use std::path::PathBuf;
use std::process::Stdio;
use std::sync::PoisonError;
use std::time::Duration;

use anclav_app::{OnceLogin, Ran, Unreached};
use anclav_domain::{Exit, Server, ServerHop, ServerSecrets};

use crate::askpass::OneAnswer;
use crate::command::{call_as, ran, remote};
use crate::command_login::Login;
use crate::own_key_stage::StagedOwnKey;
use crate::route::Relay;
use crate::{Result, SshRemote, bounded, host_key, run_dir};

/// ssh's own exit code when it could not connect or log in.
const SSH_FAILED: i32 = 255;

impl SshRemote {
    pub(crate) fn login_once(
        &self,
        server: &Server,
        secrets: &ServerSecrets,
        login: OnceLogin<'_>,
        command: &str,
        stdin: &[u8],
        limit: Duration,
    ) -> Result<Ran> {
        let gate = self.gate(&server.id);
        let _guard = gate.lock().unwrap_or_else(PoisonError::into_inner);
        self.private_dirs(&server.id)?;
        confirmed_pin(server, &(self.known_hosts)(&server.id))?;
        let route = server.route.clone().join(secrets.route.clone())?;
        let mut paths = self.paths(server, !matches!(route, Exit::System));
        if let Some(r) = &paths.route {
            run_dir::check_socket_path(r)?;
        }
        self.ensure_relay(server, &route)?;
        if let Some(relay) = self.lock().get(&server.id).and_then(|open| open.relay.as_ref()) {
            relay.clear();
        }
        // Its own connection, shared with nothing.
        paths.control = PathBuf::new();
        let socket = self.run.join(format!("s-{}.ask", server.id));
        let staged_key;
        let (way, _answer) = match login {
            OnceLogin::OwnKey(name) => {
                let raw = self.home.join(".ssh").join(name.as_str());
                if !raw.is_file() {
                    return Err(format!("no key pair {name} in ~/.ssh").into());
                }
                staged_key = StagedOwnKey::stage(&raw, &self.run)?;
                (Login::OwnKey { file: staged_key.path() }, None)
            }
            OnceLogin::Password { password, method } => {
                run_dir::check_socket_path(&socket)?;
                let answer = OneAnswer::serve(&socket, password)?;
                let way = Login::Password {
                    askpass: &self.askpass,
                    socket: &socket,
                    method,
                };
                (way, Some(answer))
            }
        };
        let wrapped = bounded::on_server(&remote(command), limit)?;
        let child = call_as(server, &paths, self.pipe(), &way, &[])
            .command()
            .arg(wrapped)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let out = bounded::finish_on_server(child, limit, zeroize::Zeroizing::new(stdin.to_vec()))?;
        if out.status.code() != Some(SSH_FAILED) {
            return Ok(ran(out));
        }
        let routed = self
            .lock()
            .get(&server.id)
            .and_then(|open| open.relay.as_ref().and_then(Relay::failure));
        let (hop, reason) = routed.unwrap_or_else(|| {
            let said = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            (ServerHop::Server, said)
        });
        Err(Box::new(Unreached { hop, reason }))
    }
}

/// Refuses unless every host key pinned for `server` is the one the person
/// confirmed is their server's: a password or their key goes nowhere else.
fn confirmed_pin(server: &Server, known_hosts: &std::path::Path) -> Result<()> {
    let pinned = host_key::pinned_all(known_hosts)?;
    let confirmed = server.host_key_confirmed.as_deref();
    if pinned.is_empty() || pinned.iter().any(|k| Some(k.fingerprint.as_str()) != confirmed) {
        return Err("the server's host key is not the one the person confirmed".into());
    }
    Ok(())
}
