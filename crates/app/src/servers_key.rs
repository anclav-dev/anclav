//! A server that does not take the app's key yet (ADR 0019): the app adds the
//! key itself, once, with what the person picks for that one login: one key
//! pair of theirs in `~/.ssh`, or the account's password typed once. Nothing
//! they did not pick is offered (no agent, no other key), and only to the
//! server whose pinned host key they confirmed is theirs. The key line is only
//! appended to the login user's `authorized_keys`; then the server is checked
//! with the app's key as always.

use std::time::Duration;

use anclav_domain::{
    KeyName, KeySetupError, PasswordMethod, Server, ServerHealth, ServerHop, ServerId, ServerKey, SshRefusal,
    add_login_key_script, parse_authorized_key_line,
};

use crate::error::{AppError, StepExt};
use crate::ports::{OnceLogin, OwnKeyInfo, ProfileStore, RemoteHost, ServerStore, ServerVault, Unreached};
use crate::servers::ServersService;

/// Logging in and adding one line takes seconds; a server that hangs on it
/// fails the step instead of holding it.
const KEY_SETUP_LIMIT: Duration = Duration::from_secs(60);

/// The server's last check got as far as the server, which turned the app's
/// key away: `Some(keys_only)`, `keys_only` when it said it takes no password
/// for the account either.
pub fn key_refused(server: &Server) -> Option<bool> {
    match &server.health {
        ServerHealth::Unreachable {
            hop: ServerHop::Server,
            reason,
        } => match SshRefusal::read(reason) {
            Some(SshRefusal::Denied { keys_only }) => Some(keys_only),
            _ => None,
        },
        _ => None,
    }
}

impl<P: ProfileStore, S: ServerStore, R: RemoteHost, K: ServerVault> ServersService<'_, P, S, R, K> {
    /// The key pairs in `~/.ssh` with their fingerprints and comments, for the
    /// person to pick the one that logs in once.
    pub fn own_key_infos(&self) -> Result<Vec<OwnKeyInfo>, AppError> {
        self.remote.own_key_infos().step("list the keys in ~/.ssh")
    }

    /// Whether the person confirmed the host key pinned for `server` now.
    pub fn host_key_confirmed(&self, server: &Server) -> Result<bool, AppError> {
        let pinned = self.host_key(&server.id)?;
        Ok(matches!(
            (pinned, &server.host_key_confirmed),
            (Some(pin), Some(confirmed)) if &pin.fingerprint == confirmed
        ))
    }

    /// Keeps the person's word that the host key pinned for the server,
    /// `fingerprint` (`SHA256:…`, as they compared it with the server's own
    /// console), is their server's. Refused when nothing is pinned or the pin
    /// is another key than the one they were shown.
    pub fn confirm_host_key(&self, id: &ServerId, fingerprint: &str) -> Result<Server, AppError> {
        let server = self.get(id)?;
        match self.host_key(id)? {
            Some(pin) if pin.fingerprint == fingerprint => {}
            _ => return Err(setup_error(&server, KeySetupError::HostKeyUnconfirmed)),
        }
        self.change(id, |s| s.host_key_confirmed = Some(fingerprint.to_owned()))
    }

    /// Adds the app's key with one login as the server's user with
    /// `password`, then checks the server with the app's key. The password
    /// goes to that login only, by the one way the server's last refusal
    /// listed; nothing keeps it.
    pub fn add_key_with_password(&self, id: &ServerId, password: &str) -> Result<Server, AppError> {
        let server = self.get(id)?;
        if password.is_empty() || password.contains(['\n', '\r']) {
            return Err(setup_error(&server, KeySetupError::PasswordLine));
        }
        let method = match &server.health {
            ServerHealth::Unreachable { reason, .. } => PasswordMethod::read(reason),
            _ => PasswordMethod::Password,
        };
        self.add_key_once(&server, OnceLogin::Password { password, method })
    }

    /// Adds the app's key with one login with the person's key pair `name`
    /// in `~/.ssh` (only it), then checks the server with the app's key.
    /// A key pair with a passphrase is refused before anything is sent: the
    /// login asks nothing and uses no agent, so it could never sign with it.
    pub fn add_key_with_own_key(&self, id: &ServerId, name: &KeyName) -> Result<Server, AppError> {
        let server = self.get(id)?;
        let locked = self
            .own_key_infos()?
            .iter()
            .any(|k| &k.name == name && k.passphrase);
        if locked {
            return Err(setup_error(&server, KeySetupError::KeyHasPassphrase));
        }
        self.add_key_once(&server, OnceLogin::OwnKey(name))
    }

    fn add_key_once(&self, server: &Server, login: OnceLogin<'_>) -> Result<Server, AppError> {
        if !self.host_key_confirmed(server)? {
            return Err(setup_error(server, KeySetupError::HostKeyUnconfirmed));
        }
        self.add_key(server, login)?;
        let checked = self.check(&server.id)?;
        if key_refused(&checked).is_some() {
            return Err(setup_error(&checked, KeySetupError::StillRefused));
        }
        Ok(checked)
    }

    /// Appends the app's public key to the login user's `authorized_keys`
    /// with one login as `login` says. Getting in and then failing there is
    /// an error in the server's own words.
    fn add_key(&self, server: &Server, login: OnceLogin<'_>) -> Result<(), AppError> {
        let raw = match &server.key {
            ServerKey::Keychain(public) => public.as_str().to_owned(),
            ServerKey::Own(name) => self
                .remote
                .own_public_key(name)
                .step("read the server's public key")?,
        };
        let line = parse_authorized_key_line(&raw)?;
        let secrets = self.vault.get(&server.id).step("read the server's secrets")?;
        let command = format!("sh -c '{}'", add_login_key_script());
        let stdin = format!("{line}\n");
        let ran = match self.remote.login_once(
            server,
            &secrets,
            login,
            &command,
            stdin.as_bytes(),
            KEY_SETUP_LIMIT,
        ) {
            Ok(ran) => ran,
            Err(e) => {
                return match e.downcast::<Unreached>() {
                    Ok(why) => Err(setup_error(server, refusal(&why, login))),
                    Err(e) => Err(e).step("log in to the server once"),
                };
            }
        };
        if ran.code == Some(0) {
            return Ok(());
        }
        let said = match ran.stderr.trim() {
            "" => format!("it ended with {:?}", ran.code),
            words => words.to_owned(),
        };
        Err(AppError::ServerPartFailed {
            server: server.name.to_string(),
            step: "adding the key",
            said,
        })
    }
}

fn setup_error(server: &Server, why: KeySetupError) -> AppError {
    AppError::ServerKeySetup {
        server: server.name.to_string(),
        why,
    }
}

/// What a one-time login's failure means for the person.
fn refusal(why: &Unreached, login: OnceLogin<'_>) -> KeySetupError {
    if why.hop == ServerHop::Route {
        return KeySetupError::Route;
    }
    let password = matches!(login, OnceLogin::Password { .. });
    match SshRefusal::read(&why.reason) {
        Some(SshRefusal::HostKeyChanged) => KeySetupError::HostKeyChanged,
        Some(SshRefusal::NoAnswer) => KeySetupError::NoAnswer,
        Some(SshRefusal::Denied { keys_only: true }) if password => KeySetupError::NoPasswords,
        Some(SshRefusal::Denied { .. }) if password => KeySetupError::WrongPassword,
        Some(SshRefusal::Denied { .. }) => KeySetupError::KeyRefused,
        None => KeySetupError::Other(why.reason.clone()),
    }
}

#[cfg(test)]
#[path = "servers_key_tests.rs"]
mod tests;
