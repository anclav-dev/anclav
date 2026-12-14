//! Old guest images: each update imports a new one (1.5 GB), and the ones
//! before it stay until nothing needs them. An image is needed while it is the
//! current one, while a running machine boots from it, and while a profile's
//! state names it (the image its machine last started with). The rest is
//! removed after an import (when the person keeps that on) or on their ask.

use std::collections::BTreeSet;

use anclav_domain::ProfileId;

use crate::error::{AppError, StepExt};
use crate::ports::{ImageCatalog, KeptImages, MachineRuntime, ProfileStore, StoredImage};

#[derive(Debug)]
pub struct ImageService<'a, I, S, R> {
    pub images: &'a I,
    pub store: &'a S,
    pub runtime: &'a R,
}

/// What removing the old images did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Removed {
    pub images: usize,
    /// What their files took on the disk.
    pub bytes: u64,
}

impl<I: ImageCatalog + KeptImages, S: ProfileStore, R: MachineRuntime> ImageService<'_, I, S, R> {
    /// The images nothing needs, with what they take. Listed before what is
    /// needed is read: an image imported meanwhile is not among them.
    pub fn unused(&self) -> Result<Vec<StoredImage>, AppError> {
        let stored = self.images.stored().step("list the images")?;
        let needed = self.needed(&stored)?;
        Ok(stored.into_iter().filter(|i| !needed.contains(&i.id)).collect())
    }

    /// What every image kept takes on the disk.
    pub fn stored_bytes(&self) -> Result<u64, AppError> {
        Ok(self
            .images
            .stored()
            .step("list the images")?
            .iter()
            .map(|i| i.bytes)
            .sum())
    }

    /// Removes the images nothing needs.
    pub fn remove_unused(&self) -> Result<Removed, AppError> {
        let mut done = Removed::default();
        for image in self.unused()? {
            self.images.remove(&image.id).step("remove an old image")?;
            done.images += 1;
            done.bytes += image.bytes;
        }
        Ok(done)
    }

    /// The current image, the ones the profiles' states name (unreadable
    /// profile folders' too) and the ones running machines booted from.
    fn needed(&self, stored: &[StoredImage]) -> Result<BTreeSet<String>, AppError> {
        let mut needed = BTreeSet::new();
        let current = self.images.current().step("find the guest image")?;
        needed.extend(current.map(|i| i.id));
        let mut ids: Vec<ProfileId> = self
            .store
            .list()
            .step("list profiles")?
            .into_iter()
            .map(|p| p.id)
            .collect();
        let unreadable = self.store.unreadable().step("read the profile folders")?;
        ids.extend(
            unreadable
                .iter()
                .filter_map(|u| ProfileId::try_from(u.folder.as_str()).ok()),
        );
        for id in &ids {
            needed.extend(self.store.state(id).step("load machine state")?.image);
            let booted = self
                .runtime
                .booted_kernel(id)
                .step("read what the machine booted")?;
            if let Some(kernel) = booted {
                needed.extend(
                    stored
                        .iter()
                        .filter(|i| kernel.starts_with(&i.folder))
                        .map(|i| i.id.clone()),
                );
            }
        }
        Ok(needed)
    }
}

#[cfg(test)]
#[path = "images_tests.rs"]
mod tests;
