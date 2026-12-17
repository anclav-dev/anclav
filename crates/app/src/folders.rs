//! Profile folders: listing, creating, renaming, deleting and assigning profiles.
//! Every mutation holds the folders lock (`FolderStore::lock`), and when both
//! locks are needed the strict order is always `folder_lock -> profile_lock`
//! (never reversed). Deleting a folder clears `folder = None` on its profiles
//! under each profile's lock and never deletes profiles.

use anclav_domain::{
    FOLDERS_MAX, FolderError, FolderId, FolderName, Profile, ProfileFolder, ProfileId, check_folder_color,
};
use rand::Rng;

use crate::error::{AppError, StepExt};
use crate::ports::{PortResult, ProfileStore};
use crate::stored;

/// Exclusive lock over the folders list, held until dropped ([`FolderStore::lock`]).
#[must_use = "the lock is released when this is dropped"]
pub struct FolderLock {
    _guard: Box<dyn std::any::Any>,
}

impl FolderLock {
    /// Holds `guard` (whatever keeps the adapter's lock) until dropped.
    pub fn new(guard: impl std::any::Any) -> Self {
        Self {
            _guard: Box::new(guard),
        }
    }
}

impl std::fmt::Debug for FolderLock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FolderLock")
    }
}

/// Where the person's profile folders are persisted.
pub trait FolderStore {
    fn list(&self) -> PortResult<Vec<ProfileFolder>>;
    /// Made under the folders' lock only: the store checks the data's format there.
    fn save_all(&self, folders: &[ProfileFolder]) -> PortResult<()>;
    /// Waits for, then holds, exclusive access to the folders list so concurrent
    /// edits cannot lose updates or race with profile folder assignment.
    fn lock(&self) -> PortResult<FolderLock>;
}

#[derive(Debug)]
pub struct FolderService<'a, F, P> {
    folders: &'a F,
    profiles: &'a P,
}

impl<'a, F: FolderStore, P: ProfileStore> FolderService<'a, F, P> {
    pub fn new(folders: &'a F, profiles: &'a P) -> Self {
        Self { folders, profiles }
    }

    pub fn list(&self) -> Result<Vec<ProfileFolder>, AppError> {
        self.folders.list().step("list folders")
    }

    pub fn create(&self, name: &str, color: u8, rng: &mut impl Rng) -> Result<ProfileFolder, AppError> {
        let name = FolderName::parse(name)?;
        let color = check_folder_color(color)?;
        let _lock = self.folders.lock().step("lock folders")?;
        let mut all = self.list()?;
        if all.len() >= FOLDERS_MAX {
            return Err(FolderError::TooMany { max: FOLDERS_MAX }.into());
        }
        if all.iter().any(|f| f.name.eq_ignore_case(&name)) {
            return Err(FolderError::DuplicateName(name.to_string()).into());
        }
        let id = loop {
            let candidate = FolderId::generate(rng);
            if !all.iter().any(|f| f.id == candidate) {
                break candidate;
            }
        };
        let folder = ProfileFolder::new(id, name, color)?;
        all.push(folder.clone());
        self.folders.save_all(&all).step("save folders")?;
        Ok(folder)
    }

    pub fn rename(&self, id: &FolderId, name: &str, color: u8) -> Result<ProfileFolder, AppError> {
        self.rename_opt(id, name, Some(color))
    }

    /// Renames a folder under `FolderStore::lock()`, updating its color when
    /// `color` is `Some` or preserving its current color atomically when `None`.
    pub fn rename_opt(
        &self,
        id: &FolderId,
        name: &str,
        color: Option<u8>,
    ) -> Result<ProfileFolder, AppError> {
        let name = FolderName::parse(name)?;
        let color = color.map(check_folder_color).transpose()?;
        let _lock = self.folders.lock().step("lock folders")?;
        let mut all = self.list()?;
        let index = all
            .iter()
            .position(|f| &f.id == id)
            .ok_or_else(|| AppError::FolderNotFound(id.clone()))?;
        if all
            .iter()
            .enumerate()
            .any(|(i, f)| i != index && f.name.eq_ignore_case(&name))
        {
            return Err(FolderError::DuplicateName(name.to_string()).into());
        }
        all[index].name = name;
        if let Some(color) = color {
            all[index].color = color;
        }
        let updated = all[index].clone();
        self.folders.save_all(&all).step("save folders")?;
        Ok(updated)
    }

    /// Removes folder `id` and clears `folder = None` on every profile in it
    /// under each profile's lock (strict order: `folder_lock -> profile_lock`).
    /// Returns the ids of profiles whose folder was cleared. Never deletes profiles.
    pub fn delete(&self, id: &FolderId) -> Result<Vec<ProfileId>, AppError> {
        let _lock = self.folders.lock().step("lock folders")?;
        let mut all = self.list()?;
        let before = all.len();
        all.retain(|f| &f.id != id);
        if all.len() == before {
            return Err(AppError::FolderNotFound(id.clone()));
        }
        self.folders.save_all(&all).step("save folders")?;
        let profiles = self.profiles.list().step("list profiles")?;
        let mut cleared = Vec::new();
        for profile in profiles {
            if profile.folder.as_ref() != Some(id) {
                continue;
            }
            match stored::update(self.profiles, &profile.id, |p| {
                if p.folder.as_ref() == Some(id) {
                    p.folder = None;
                }
                Ok(())
            }) {
                Ok(_) => cleared.push(profile.id),
                // Concurrently deleted between listing and locking: nothing to clear.
                Err(AppError::NotFound(_)) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(cleared)
    }

    /// Assigns `profile_id` to `folder_id`, or unassigns it when `None`.
    /// Holds `folder_lock -> profile_lock` so a concurrent `delete` cannot leave
    /// a dangling folder id on the profile.
    pub fn assign_profile(
        &self,
        profile_id: &ProfileId,
        folder_id: Option<&FolderId>,
    ) -> Result<Profile, AppError> {
        let _lock = self.folders.lock().step("lock folders")?;
        if let Some(fid) = folder_id {
            let all = self.list()?;
            if !all.iter().any(|f| &f.id == fid) {
                return Err(AppError::FolderNotFound(fid.clone()));
            }
        }
        let (profile, ()) = stored::update(self.profiles, profile_id, |p| {
            p.folder = folder_id.cloned();
            Ok(())
        })?;
        Ok(profile)
    }

    /// Verifies `folder` exists under `folder_lock` and runs `work` while still
    /// holding it (order: `folder_lock -> profile_lock`), preventing a concurrent
    /// `delete` from racing between validation and profile creation.
    pub fn with_verified_folder<T>(
        &self,
        folder: Option<&FolderId>,
        work: impl FnOnce(Option<FolderId>) -> Result<T, AppError>,
    ) -> Result<T, AppError> {
        let Some(fid) = folder else {
            return work(None);
        };
        let _lock = self.folders.lock().step("lock folders")?;
        if !self.list()?.iter().any(|f| &f.id == fid) {
            return Err(AppError::FolderNotFound(fid.clone()));
        }
        work(Some(fid.clone()))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use anclav_domain::{FOLDER_COLOR_MAX, FOLDER_COLOR_MIN, FOLDERS_MAX, FolderError};
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;
    use crate::fakes::{FakeHost, FakeStore, FakeVault};
    use crate::profiles::ProfileService;

    #[derive(Default)]
    struct FakeFolders {
        items: RefCell<Vec<ProfileFolder>>,
        locks_taken: Cell<usize>,
        held: Rc<Cell<bool>>,
    }

    struct HeldGuard(Rc<Cell<bool>>);

    impl Drop for HeldGuard {
        fn drop(&mut self) {
            self.0.set(false);
        }
    }

    impl FolderStore for FakeFolders {
        fn list(&self) -> PortResult<Vec<ProfileFolder>> {
            Ok(self.items.borrow().clone())
        }
        fn save_all(&self, folders: &[ProfileFolder]) -> PortResult<()> {
            assert!(self.held.get(), "save_all must run under folder lock");
            *self.items.borrow_mut() = folders.to_vec();
            Ok(())
        }
        fn lock(&self) -> PortResult<FolderLock> {
            assert!(!self.held.get(), "re-entrant folder lock would deadlock");
            self.locks_taken.set(self.locks_taken.get() + 1);
            self.held.set(true);
            Ok(FolderLock::new(HeldGuard(self.held.clone())))
        }
    }

    fn make_profile(store: &FakeStore, name: &str, seed: u64) -> Profile {
        ProfileService::new(store, &FakeHost, &FakeVault::default())
            .create(name, &mut StdRng::seed_from_u64(seed))
            .unwrap()
    }

    #[test]
    fn folders_validate_uniqueness_and_limit() {
        let folders = FakeFolders::default();
        let profiles = FakeStore::default();
        let svc = FolderService::new(&folders, &profiles);
        let mut rng = StdRng::seed_from_u64(1);

        let work = svc.create("  Работа  ", FOLDER_COLOR_MIN, &mut rng).unwrap();
        assert_eq!(work.name.as_str(), "Работа");
        assert!(matches!(
            svc.create("работа", 2, &mut rng),
            Err(AppError::Folder(FolderError::DuplicateName(n))) if n == "работа"
        ));
        assert!(matches!(
            svc.create("Bad color", 0, &mut rng),
            Err(AppError::Folder(FolderError::Color))
        ));

        for i in 1..FOLDERS_MAX {
            svc.create(&format!("Folder {i}"), FOLDER_COLOR_MAX, &mut rng)
                .unwrap();
        }
        assert!(matches!(
            svc.create("One too many", 1, &mut rng),
            Err(AppError::Folder(FolderError::TooMany { max: FOLDERS_MAX }))
        ));
    }

    #[test]
    fn renaming_checks_collisions_with_other_folders_only() {
        let folders = FakeFolders::default();
        let profiles = FakeStore::default();
        let svc = FolderService::new(&folders, &profiles);
        let mut rng = StdRng::seed_from_u64(2);

        let work = svc.create("Work", 1, &mut rng).unwrap();
        let _personal = svc.create("Personal", 2, &mut rng).unwrap();

        let updated = svc.rename(&work.id, "WORK", 5).unwrap();
        assert_eq!((updated.name.as_str(), updated.color), ("WORK", 5));

        assert!(matches!(
            svc.rename(&work.id, "personal", 3),
            Err(AppError::Folder(FolderError::DuplicateName(_)))
        ));
    }

    #[test]
    fn deleting_a_folder_clears_profiles_without_deleting_them() {
        let folders = FakeFolders::default();
        let profiles = FakeStore::default();
        let svc = FolderService::new(&folders, &profiles);
        let mut rng = StdRng::seed_from_u64(3);

        let a = make_profile(&profiles, "Client A", 1);
        let b = make_profile(&profiles, "Client B", 2);
        let work = svc.create("Work", 1, &mut rng).unwrap();
        let other = svc.create("Other", 2, &mut rng).unwrap();

        let missing = FolderId::generate(&mut rng);
        assert!(matches!(
            svc.assign_profile(&a.id, Some(&missing)),
            Err(AppError::FolderNotFound(id)) if id == missing
        ));

        let a = svc.assign_profile(&a.id, Some(&work.id)).unwrap();
        let b = svc.assign_profile(&b.id, Some(&other.id)).unwrap();
        assert_eq!(a.folder, Some(work.id.clone()));
        assert_eq!(b.folder, Some(other.id.clone()));

        let cleared = svc.delete(&work.id).unwrap();
        assert_eq!(cleared, vec![a.id.clone()]);
        assert_eq!(svc.list().unwrap(), vec![other.clone()]);

        let a_after = profiles.load(&a.id).unwrap().unwrap();
        let b_after = profiles.load(&b.id).unwrap().unwrap();
        assert_eq!(a_after.folder, None);
        assert_eq!(b_after.folder, Some(other.id));
    }

    #[test]
    fn mutations_and_verified_creation_acquire_and_release_the_folder_lock() {
        let folders = FakeFolders::default();
        let profiles = FakeStore::default();
        let svc = FolderService::new(&folders, &profiles);
        let mut rng = StdRng::seed_from_u64(4);

        let work = svc.create("Work", 1, &mut rng).unwrap();
        assert_eq!(folders.locks_taken.get(), 1);
        assert!(!folders.held.get());

        svc.rename(&work.id, "Clients", 2).unwrap();
        assert_eq!(folders.locks_taken.get(), 2);

        let created = svc
            .with_verified_folder(Some(&work.id), |fid| {
                assert!(folders.held.get(), "folder lock must stay held during creation");
                let vault = FakeVault::default();
                let psvc = ProfileService::new(&profiles, &FakeHost, &vault);
                psvc.create_in_folder(
                    "Alpha",
                    psvc.draw(&mut rng),
                    psvc.new_resources(),
                    anclav_domain::Location::Local,
                    fid,
                )
            })
            .unwrap();
        assert_eq!(created.folder, Some(work.id.clone()));
        assert_eq!(folders.locks_taken.get(), 3);
        assert!(!folders.held.get());

        // Missing folder fails before running the callback: no partial profile created.
        let missing = FolderId::generate(&mut rng);
        let mut ran = false;
        let err = svc.with_verified_folder(Some(&missing), |_| {
            ran = true;
            Ok(())
        });
        assert!(matches!(err, Err(AppError::FolderNotFound(id)) if id == missing));
        assert!(!ran);
        assert_eq!(profiles.list().unwrap().len(), 1);
    }
}
