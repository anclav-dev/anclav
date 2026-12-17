//! Forgetting a server profile on this computer only (W21-03): when its server
//! is gone for good (expired, destroyed, another address) or refuses this
//! install, the usual delete cannot ask it to stop and remove the machine, so
//! the profile would stay listed with its secrets forever, and its server
//! could never be removed. The person asks for this explicitly; what may stay
//! on the server is said back.

use anclav_domain::{ProfileId, ProfileSecrets, ServerId};

use crate::error::{AppError, StepExt};
use crate::ports::{
    HostInfo, MachineReach, MachineRuntime, ProfileStore, RuntimeStatus, SecretVault, SshKeys,
};
use crate::profiles::ProfileService;
use crate::stored::Locked;

/// What a profile forgotten here may have left on its server: its folder
/// (`profiles/<id>` in the server part's data folder), its disk and, in Direct
/// VPS mode, what it made in the server user's home. Its id is never used
/// again here, so nothing of this install reaches that folder again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOnServer {
    pub server: ServerId,
    pub id: ProfileId,
    pub direct: bool,
}

impl<S: ProfileStore, H: HostInfo, V: SecretVault> ProfileService<'_, S, H, V> {
    /// Removes server profile `id` from this computer only: its local run and
    /// state files, its ssh keys, its secrets and its folder; the server is not
    /// asked. Refused while the server answers (the usual delete removes the
    /// machine there too) and for a profile on this computer.
    pub fn forget_here(
        &self,
        id: &ProfileId,
        runtime: &impl MachineRuntime,
        keys: &impl SshKeys,
    ) -> Result<LeftOnServer, AppError> {
        // No change may be saved into the folder while it goes.
        let locked = Locked::take(self.store, id)?;
        let profile = locked.load()?;
        let Some(server) = profile.location.server().cloned() else {
            return Err(AppError::NotOnServer(id.clone()));
        };
        match runtime.status(id) {
            // Not reached: the last thing known of it is all there is.
            Ok(RuntimeStatus::Running {
                reach: MachineReach::Unreachable { .. },
                ..
            })
            | Err(_) => {}
            Ok(RuntimeStatus::Running { .. }) => return Err(AppError::Running(id.clone())),
            Ok(_) => return Err(AppError::ServerAnswers(id.clone())),
        }
        runtime.remove(id).step("remove the machine's files here")?;
        if let Some(key) = &profile.vault_id {
            self.vault
                .set(key, &ProfileSecrets::default())
                .step("forget the profile's secrets")?;
        }
        keys.delete(id).step("delete keys")?;
        self.store.delete(id).step("delete profile")?;
        Ok(LeftOnServer {
            server,
            id: id.clone(),
            direct: profile.is_direct_host(),
        })
    }
}

#[cfg(test)]
#[path = "profiles_forget_tests.rs"]
mod tests;
