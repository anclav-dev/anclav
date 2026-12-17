//! Renaming, moving and removing the machine's entries. A project root is
//! never changed this way (`FileService::may_change`): sync would see the
//! project's files gone and remove them on this computer too. A project goes
//! only by stopping its sync or removing it.

use anclav_domain::{EntryName, FileAsk, GuestPath, ProfileId, ProjectName};

use super::FileService;
use crate::error::AppError;
use crate::ports::{HostFiles, MachineRuntime};

impl<R: MachineRuntime, H: HostFiles> FileService<'_, R, H> {
    /// Gives `path` the name `to` in its folder; `bound` is the profile's projects.
    pub fn rename(
        &self,
        id: &ProfileId,
        path: GuestPath,
        to: EntryName,
        bound: &[ProjectName],
    ) -> Result<(), AppError> {
        self.may_change(id, &path, bound)?;
        self.done(id, FileAsk::Rename { path, to })
    }

    /// Moves `path` to `to`, in another folder of the machine's disk; `bound`
    /// is the profile's projects.
    pub fn move_to(
        &self,
        id: &ProfileId,
        path: GuestPath,
        to: GuestPath,
        bound: &[ProjectName],
    ) -> Result<(), AppError> {
        self.may_change(id, &path, bound)?;
        self.done(id, FileAsk::Move { path, to })
    }

    /// Removes `path` (a link itself, never what it leads to); `bound` is the
    /// profile's projects.
    pub fn delete(&self, id: &ProfileId, path: GuestPath, bound: &[ProjectName]) -> Result<(), AppError> {
        self.may_change(id, &path, bound)?;
        self.done(id, FileAsk::Delete { path })
    }
}

#[cfg(test)]
#[path = "files_change_tests.rs"]
mod tests;
