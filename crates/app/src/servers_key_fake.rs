//! The fake server of `servers_key_tests.rs`.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::time::Duration;

use anclav_domain::{KeyName, PROBE, Server, ServerHop, ServerId, ServerSecrets};

use super::{OWN_KEY, PROBE_OUT};
use crate::ports::{HostKey, NewKey, OnceLogin, OwnKeyInfo, PortResult, Ran, RemoteHost, Unreached};

/// A server that takes the app's key once a one-time login added it: with the
/// person's key when `own_key_works`, with `password` when it is right.
#[derive(Default)]
pub(super) struct KeyServer {
    pub(super) takes_app_key: Cell<bool>,
    pub(super) own_key_works: Cell<bool>,
    /// The host key pinned at the first check; `None` before it.
    pub(super) pin: RefCell<Option<String>>,
    pub(super) password: RefCell<String>,
    pub(super) keys_only: Cell<bool>,
    pub(super) host_key_changed: Cell<bool>,
    pub(super) route_down: Cell<bool>,
    /// The key is added but the server still turns it away (its sshd reads another file).
    pub(super) ignores_added_key: Cell<bool>,
    pub(super) script_fails: Cell<bool>,
    /// The person's key pair has a passphrase.
    pub(super) locked_key: Cell<bool>,
    /// (the login as `Debug` shows it, command, stdin) of each one-time login.
    pub(super) logins: RefCell<Vec<(String, String, String)>>,
}

impl KeyServer {
    fn denied(&self) -> String {
        if self.keys_only.get() {
            "root@box: Permission denied (publickey).".into()
        } else {
            "root@box: Permission denied (publickey,password).".into()
        }
    }
}

fn unreached(hop: ServerHop, reason: impl Into<String>) -> crate::error::AdapterError {
    Box::new(Unreached {
        hop,
        reason: reason.into(),
    })
}

impl RemoteHost for KeyServer {
    fn own_keys(&self) -> PortResult<Vec<KeyName>> {
        Ok(vec![KeyName::try_from("id_ed25519")?])
    }
    fn own_public_key(&self, _: &KeyName) -> PortResult<String> {
        Ok(OWN_KEY.to_owned())
    }
    fn own_key_infos(&self) -> PortResult<Vec<OwnKeyInfo>> {
        Ok(vec![OwnKeyInfo {
            name: KeyName::try_from("id_ed25519")?,
            kind: "ssh-ed25519".into(),
            fingerprint: "SHA256:own".into(),
            comment: String::new(),
            passphrase: self.locked_key.get(),
        }])
    }
    fn new_key(&self) -> PortResult<NewKey> {
        Err("unused".into())
    }
    fn connect(&self, _: &Server, _: &ServerSecrets) -> PortResult<()> {
        if self.takes_app_key.get() {
            Ok(())
        } else {
            Err(unreached(ServerHop::Server, self.denied()))
        }
    }
    fn exec(&self, _: &Server, command: &str, stdin: &[u8], _: Duration) -> PortResult<Ran> {
        assert!(
            command == "sh -s" && stdin.ends_with(PROBE.as_bytes()),
            "{command}"
        );
        Ok(Ran {
            code: Some(0),
            stdout: PROBE_OUT.as_bytes().to_vec(),
            stderr: String::new(),
        })
    }
    fn upload(&self, _: &Server, _: &Path, _: &str, _: &str, _: &mut dyn FnMut(u64)) -> PortResult<()> {
        Ok(())
    }
    fn forward(&self, _: &Server, _: &Path, _: &str) -> PortResult<()> {
        Ok(())
    }
    fn disconnect(&self, _: &ServerId) -> PortResult<()> {
        Ok(())
    }
    fn host_key(&self, _: &ServerId) -> PortResult<Option<HostKey>> {
        Ok(self.pin.borrow().clone().map(|fingerprint| HostKey {
            kind: "ssh-ed25519".into(),
            fingerprint,
        }))
    }
    fn login_once(
        &self,
        _: &Server,
        _: &ServerSecrets,
        login: OnceLogin<'_>,
        command: &str,
        stdin: &[u8],
        _: Duration,
    ) -> PortResult<Ran> {
        let body = String::from_utf8_lossy(stdin).into_owned();
        self.logins
            .borrow_mut()
            .push((format!("{login:?}"), command.to_owned(), body));
        if self.route_down.get() {
            return Err(unreached(ServerHop::Route, "the proxy refused the connection"));
        }
        if self.host_key_changed.get() {
            return Err(unreached(ServerHop::Server, "Host key verification failed."));
        }
        let gets_in = match login {
            OnceLogin::OwnKey(_) => self.own_key_works.get(),
            OnceLogin::Password { password, .. } => {
                !self.keys_only.get() && password == *self.password.borrow()
            }
        };
        if !gets_in {
            return Err(unreached(ServerHop::Server, self.denied()));
        }
        if self.script_fails.get() {
            return Ok(Ran {
                code: Some(1),
                stdout: Vec::new(),
                stderr: ".ssh is not a folder\n".into(),
            });
        }
        if !self.ignores_added_key.get() {
            self.takes_app_key.set(true);
        }
        Ok(Ran {
            code: Some(0),
            ..Ran::default()
        })
    }
}
