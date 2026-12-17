//! The stores and vault a test of the server machines runs with: one profile,
//! one server, no secrets.
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

use anclav_app::{
    AdapterError, MachineState, ProfileLock, ProfileStore, SecretVault, ServerStore, ServerVault,
    UnreadableProfile,
};
use anclav_domain::{Profile, ProfileId, ProfileSecrets, Server, ServerId, ServerSecrets, VaultId};

use super::RemoteMachines;

type PortResult<T> = Result<T, AdapterError>;

pub(crate) struct OneProfile(pub(crate) Profile);
impl ProfileStore for OneProfile {
    fn list(&self) -> PortResult<Vec<Profile>> {
        Ok(vec![self.0.clone()])
    }
    fn unreadable(&self) -> PortResult<Vec<UnreadableProfile>> {
        Ok(Vec::new())
    }
    fn load(&self, id: &ProfileId) -> PortResult<Option<Profile>> {
        Ok((id == &self.0.id).then(|| self.0.clone()))
    }
    fn save(&self, _: &Profile) -> PortResult<()> {
        unreachable!()
    }
    fn create(&self, _: &Profile) -> PortResult<bool> {
        unreachable!()
    }
    fn try_lock(&self, id: &ProfileId) -> PortResult<Option<ProfileLock>> {
        self.lock(id).map(Some)
    }
    fn lock(&self, _: &ProfileId) -> PortResult<ProfileLock> {
        Ok(ProfileLock::new(()))
    }
    fn machine_lock(&self, _: &ProfileId) -> PortResult<ProfileLock> {
        Ok(ProfileLock::new(()))
    }
    fn claims_lock(&self) -> PortResult<ProfileLock> {
        Ok(ProfileLock::new(()))
    }
    fn try_lease(&self, _: &ProfileId) -> PortResult<Option<ProfileLock>> {
        Ok(Some(ProfileLock::new(())))
    }
    fn delete(&self, _: &ProfileId) -> PortResult<()> {
        unreachable!()
    }
    fn state(&self, _: &ProfileId) -> PortResult<MachineState> {
        Ok(MachineState::default())
    }
    fn set_state(&self, _: &ProfileId, _: &MachineState) -> PortResult<()> {
        Ok(())
    }
}

pub(crate) struct OneServer(pub(crate) Server);
impl ServerStore for OneServer {
    fn list(&self) -> PortResult<Vec<Server>> {
        Ok(vec![self.0.clone()])
    }
    fn save(&self, _: &Server) -> PortResult<()> {
        unreachable!()
    }
    fn update(&self, _: &ServerId, _: &mut dyn FnMut(&mut Server)) -> PortResult<Option<Server>> {
        unreachable!()
    }
    fn delete(&self, _: &ServerId) -> PortResult<()> {
        unreachable!()
    }
}

pub(crate) struct EmptyVault;
impl ServerVault for EmptyVault {
    fn get(&self, _: &ServerId) -> PortResult<ServerSecrets> {
        Ok(ServerSecrets::default())
    }
    fn set(&self, _: &ServerId, _: &ServerSecrets) -> PortResult<()> {
        unreachable!()
    }
}
impl SecretVault for EmptyVault {
    fn get(&self, _: &VaultId) -> PortResult<ProfileSecrets> {
        Ok(ProfileSecrets::default())
    }
    fn set(&self, _: &VaultId, _: &ProfileSecrets) -> PortResult<()> {
        unreachable!()
    }
    fn keys(&self) -> PortResult<Vec<VaultId>> {
        Ok(Vec::new())
    }
}

pub(crate) type TestMachines = RemoteMachines<OneProfile, OneServer, EmptyVault>;
