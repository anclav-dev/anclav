//! Which install the commands run on a server come from (ADR 0019): profile ids
//! are unique within one install's data only, so the helper keeps the install
//! that made each profile's folder and refuses the others'. The token is
//! derived from the install's secret and the server's id (HMAC-SHA256), so no
//! two servers see the same name for one install.

use std::fs;
use std::sync::Arc;

use anclav_app::{ProfileStore, SecretVault, ServerStore, ServerVault};
use anclav_domain::{MachineCommand, OwnerToken, ProfileId, Server, ServerId, owned_command};
use ring::hmac;
use zeroize::Zeroizing;

use crate::machines::{RemoteMachines, Result};

/// The file in a server profile's local state folder that says this install
/// used the profile's folder on its server (a start or a disk there worked).
const USED_MARK: &str = "used-on-server";

/// What this install names itself with to its servers.
#[derive(Clone, Default)]
pub(crate) enum Owner {
    /// Commands name no install (tests, and builds without a data folder).
    #[default]
    Unnamed,
    /// The data directory's secret each server's token is derived from.
    Secret(Arc<Zeroizing<String>>),
    /// The secret cannot be read: nothing is sent to any server, so a damaged
    /// file never makes this install one without an owner.
    Broken(Arc<str>),
}

impl<P, S, K> RemoteMachines<P, S, K> {
    /// Names this install to every server with a token derived from `secret`
    /// (the data directory's, `anclav_store_fs::server_owner_secret`).
    #[must_use]
    pub fn with_owner(mut self, secret: Zeroizing<String>) -> Self {
        self.owner = Owner::Secret(Arc::new(secret));
        self
    }

    /// This install's secret could not be read (`why`): every command to a
    /// server is refused with that reason until it is fixed.
    #[must_use]
    pub fn with_owner_unreadable(mut self, why: &str) -> Self {
        self.owner = Owner::Broken(Arc::from(why));
        self
    }

    /// This install's token for `server`, when it has a secret.
    pub(crate) fn owner_token(&self, server: &Server) -> Option<OwnerToken> {
        match &self.owner {
            Owner::Secret(secret) => Some(token(secret, &server.id)),
            Owner::Unnamed | Owner::Broken(_) => None,
        }
    }
}

impl<P: ProfileStore, S: ServerStore, K: ServerVault + SecretVault> RemoteMachines<P, S, K> {
    /// `line` for profile `id`'s helper `command`, naming this install; refused
    /// when this install's secret cannot be read.
    pub(crate) fn owned(
        &self,
        server: &Server,
        id: &ProfileId,
        command: &MachineCommand,
        line: String,
    ) -> Result<String> {
        if let Owner::Broken(why) = &self.owner {
            return Err(format!(
                "this install's server-owner file cannot be read ({why}); nothing was sent to the server. \
                 Put the file back from a backup of this data folder, or remove it and take each server \
                 profile over again with `anclav server adopt <profile>`"
            )
            .into());
        }
        let Some(owner) = self.owner_token(server) else {
            return Ok(line);
        };
        let makes = matches!(
            command,
            MachineCommand::Start
                | MachineCommand::StartDirect
                | MachineCommand::Disk { .. }
                | MachineCommand::InitCrypt
        );
        Ok(owned_command(&owner, makes && self.used_before(id), &line))
    }

    /// Whether this install's own records show it used profile `id`'s folder
    /// on its server: a start or a disk there worked (kept since owners), or
    /// the machine's device was applied there (0.3.7 and older).
    fn used_before(&self, id: &ProfileId) -> bool {
        self.state_dir(id).join(USED_MARK).exists()
            || self
                .profiles
                .state(id)
                .is_ok_and(|state| state.applied_revision.is_some())
    }

    /// Notes that `command` worked for profile `id` on its server.
    pub(crate) fn note_used(&self, id: &ProfileId, command: &MachineCommand) {
        let made = matches!(
            command,
            MachineCommand::Start
                | MachineCommand::StartDirect
                | MachineCommand::Disk { .. }
                | MachineCommand::Adopt
        );
        let dir = self.state_dir(id);
        if made && crate::machines::private_dir(&dir).is_ok() {
            let _ = fs::write(dir.join(USED_MARK), b"");
        }
    }

    /// Hands profile `id`'s folder on its server to this install, whichever
    /// install held it: only after the person confirmed the folder is theirs
    /// (this data folder was restored or moved, and its secret changed).
    pub fn adopt(&self, id: &ProfileId) -> Result<()> {
        let server = self.server_of(id)?;
        self.helper(&server, id, &MachineCommand::Adopt, &[])?;
        Ok(())
    }
}

/// The token of the install with `secret` for server `id`.
fn token(secret: &str, id: &ServerId) -> OwnerToken {
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
    OwnerToken::from_digest(hmac::sign(&key, id.as_str().as_bytes()).as_ref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_install_has_another_token_on_each_server_and_two_installs_differ() {
        let a = ServerId::try_from("0123456789abcdef").unwrap();
        let b = ServerId::try_from("fedcba9876543210").unwrap();
        let laptop = "11".repeat(32);
        let desktop = "22".repeat(32);
        assert_eq!(token(&laptop, &a), token(&laptop, &a));
        assert_ne!(
            token(&laptop, &a),
            token(&laptop, &b),
            "servers cannot link one install"
        );
        assert_ne!(token(&laptop, &a), token(&desktop, &a));
    }

    #[test]
    fn only_a_start_after_this_install_used_the_folder_may_claim_one_from_before_owners() {
        let (_dir, sid, id, machines) = crate::machines::tests::fixture(5, |_| {});
        let machines = machines.with_owner(Zeroizing::new("11".repeat(32)));
        let server = machines.server_of(&id).unwrap();
        assert_eq!(server.id, sid);
        let start = machines
            .owned(&server, &id, &MachineCommand::Start, "x start work".into())
            .unwrap();
        assert!(
            start.starts_with("ANCLAV_OWNER=") && !start.contains("USED_BEFORE"),
            "{start}"
        );

        machines.note_used(&id, &MachineCommand::Status);
        let read = machines
            .owned(&server, &id, &MachineCommand::Start, "x start work".into())
            .unwrap();
        assert!(!read.contains("USED_BEFORE"), "a status read is no use: {read}");

        machines.note_used(
            &id,
            &MachineCommand::Disk {
                image: "i".into(),
                size_mib: 1,
            },
        );
        let used = machines
            .owned(&server, &id, &MachineCommand::Start, "x start work".into())
            .unwrap();
        assert!(used.contains(" ANCLAV_USED_BEFORE=1 x start work"), "{used}");
        let status = machines
            .owned(&server, &id, &MachineCommand::Status, "x status work".into())
            .unwrap();
        assert!(
            !status.contains("USED_BEFORE"),
            "only a start may claim: {status}"
        );
    }

    #[test]
    fn an_unreadable_owner_secret_sends_nothing_rather_than_no_owner() {
        let (_dir, _, id, machines) = crate::machines::tests::fixture(6, |_| {});
        let machines = machines.with_owner_unreadable("it is not this install's secret");
        let server = machines.server_of(&id).unwrap();
        let err = machines
            .owned(&server, &id, &MachineCommand::Status, "x status work".into())
            .unwrap_err();
        assert!(err.to_string().contains("server-owner"), "{err}");
    }
}
