//! The servers, their keys and reaching them, in memory.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anclav_domain::{
    Arch, KeyName, PROBE, PartVersion, PrivateKey, PublicKey, Server, ServerHop, ServerId, ServerSecrets,
    Sha256Hex,
};

use crate::ports::{
    HostKey, LocalPart, NewKey, PortResult, Ran, RemoteHost, ServerParts, ServerStore, ServerVault, Unreached,
};

#[derive(Debug, Default)]
pub struct FakeServers(pub RefCell<Vec<Server>>);

impl ServerStore for FakeServers {
    fn list(&self) -> PortResult<Vec<Server>> {
        Ok(self.0.borrow().clone())
    }
    fn save(&self, server: &Server) -> PortResult<()> {
        let mut all = self.0.borrow_mut();
        all.retain(|s| s.id != server.id);
        all.push(server.clone());
        Ok(())
    }
    fn update(&self, id: &ServerId, change: &mut dyn FnMut(&mut Server)) -> PortResult<Option<Server>> {
        let mut all = self.0.borrow_mut();
        Ok(all.iter_mut().find(|s| &s.id == id).map(|kept| {
            change(kept);
            kept.clone()
        }))
    }
    fn update_all(&self, change: &mut dyn FnMut(&mut Vec<Server>) -> bool) -> PortResult<()> {
        let mut all = self.0.borrow().clone();
        if change(&mut all) {
            *self.0.borrow_mut() = all;
        }
        Ok(())
    }
    fn delete(&self, id: &ServerId) -> PortResult<()> {
        self.0.borrow_mut().retain(|s| &s.id != id);
        Ok(())
    }
}

#[derive(Debug, Default)]
pub struct FakeSecrets(pub RefCell<BTreeMap<ServerId, ServerSecrets>>);

impl ServerVault for FakeSecrets {
    fn get(&self, id: &ServerId) -> PortResult<ServerSecrets> {
        Ok(self.0.borrow().get(id).cloned().unwrap_or_default())
    }
    fn set(&self, id: &ServerId, secrets: &ServerSecrets) -> PortResult<()> {
        if secrets.is_empty() {
            self.0.borrow_mut().remove(id);
        } else {
            self.0.borrow_mut().insert(id.clone(), secrets.clone());
        }
        Ok(())
    }
}

/// A server that answers the check with `probe`, or that ssh cannot reach
/// (`unreached`). Other scripts are recorded in `scripts` and succeed, but the
/// one containing `fails`'s text, which fails with its words.
#[derive(Debug, Default)]
pub struct FakeRemote {
    pub probe: RefCell<String>,
    pub unreached: RefCell<Option<(ServerHop, String)>>,
    /// The servers whose connection was closed.
    pub closed: RefCell<Vec<ServerId>>,
    /// The servers whose pinned host key was cleared.
    pub forgotten_host_keys: RefCell<Vec<ServerId>>,
    pub scripts: RefCell<Vec<String>>,
    /// The sha256 the server says it has unpacked already.
    pub unpacked: RefCell<Option<String>>,
    pub fails: RefCell<Option<(String, String)>>,
    /// (remote path, sha256) of each upload.
    pub uploads: RefCell<Vec<(String, String)>>,
    /// (command, stdin) of each command that is not a script on `sh -s`.
    pub commands: RefCell<Vec<(String, String)>>,
    /// What the exit key's probe prints (`EXIT_KEY_PROBE`).
    pub exit_probe: RefCell<String>,
}

/// Where the fake server keeps the app's files.
pub const FAKE_FOLDER: &str = "/home/u/.local/share/anclav";

impl RemoteHost for FakeRemote {
    fn own_keys(&self) -> PortResult<Vec<KeyName>> {
        Ok(vec![KeyName::try_from("id_ed25519")?])
    }
    fn new_key(&self) -> PortResult<NewKey> {
        Ok(NewKey {
            private: PrivateKey("-----BEGIN OPENSSH PRIVATE KEY-----".into()),
            public: PublicKey::try_from("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFake")?,
        })
    }
    fn connect(&self, _: &Server, _: &ServerSecrets) -> PortResult<()> {
        match self.unreached.borrow().clone() {
            Some((hop, reason)) => Err(Box::new(Unreached { hop, reason })),
            None => Ok(()),
        }
    }
    fn exec(&self, _: &Server, command: &str, stdin: &[u8], _: std::time::Duration) -> PortResult<Ran> {
        let script = String::from_utf8_lossy(stdin).into_owned();
        let ok = |out: String| Ran {
            code: Some(0),
            stdout: out.into_bytes(),
            stderr: String::new(),
        };
        if command != "sh -s" {
            self.commands
                .borrow_mut()
                .push((command.to_owned(), script.clone()));
        } else if script.ends_with(PROBE) {
            return Ok(ok(self.probe.borrow().clone()));
        } else {
            self.scripts.borrow_mut().push(script.clone());
        }
        if let Some((text, said)) = self.fails.borrow().as_ref()
            && script.contains(text.as_str())
        {
            return Ok(Ran {
                code: Some(4),
                stdout: Vec::new(),
                stderr: said.clone(),
            });
        }
        if command == anclav_domain::EXIT_KEY_PROBE {
            return Ok(ok(self.exit_probe.borrow().clone()));
        }
        if command != "sh -s" {
            return Ok(ok(String::new()));
        }
        if script.contains("pwd -P") {
            let unpacked = self.unpacked.borrow().as_ref().map(|s| format!("unpacked={s}\n"));
            return Ok(ok(format!(
                "folder={FAKE_FOLDER}\n{}",
                unpacked.unwrap_or_default()
            )));
        }
        Ok(ok(String::new()))
    }
    fn upload(
        &self,
        _: &Server,
        _: &Path,
        remote: &str,
        sha256: &str,
        sent: &mut dyn FnMut(u64),
    ) -> PortResult<()> {
        sent(1);
        self.uploads
            .borrow_mut()
            .push((remote.to_owned(), sha256.to_owned()));
        Ok(())
    }
    fn forward(&self, _: &Server, _: &Path, _: &str) -> PortResult<()> {
        Ok(())
    }
    fn disconnect(&self, id: &ServerId) -> PortResult<()> {
        self.closed.borrow_mut().push(id.clone());
        Ok(())
    }
    fn host_key(&self, _: &ServerId) -> PortResult<Option<HostKey>> {
        Ok(Some(HostKey {
            kind: "ssh-ed25519".into(),
            fingerprint: FAKE_HOST_KEY.into(),
        }))
    }
    fn forget_host_key(&self, id: &ServerId) -> PortResult<()> {
        self.forgotten_host_keys.borrow_mut().push(id.clone());
        Ok(())
    }
}

pub const FAKE_HOST_KEY: &str = "SHA256:fakefakefakefakefakefakefakefakefakefakefak";

/// The remote parts of a build: one for arm64 only.
#[derive(Debug)]
pub struct FakeParts(pub Option<LocalPart>);

pub const FAKE_PART_SHA: &str = "aa00000000000000000000000000000000000000000000000000000000000001";

impl Default for FakeParts {
    fn default() -> Self {
        Self(Some(LocalPart {
            version: PartVersion::try_from("0.1.0").unwrap_or_else(|_| unreachable!()),
            path: PathBuf::from("/parts/arm64.tar.gz"),
            sha256: Sha256Hex::try_from(FAKE_PART_SHA).unwrap_or_else(|_| unreachable!()),
            size: 1000,
        }))
    }
}

impl ServerParts for FakeParts {
    fn part(&self, arch: Arch) -> PortResult<Option<LocalPart>> {
        Ok(self.0.clone().filter(|_| arch == Arch::Arm64))
    }
}
