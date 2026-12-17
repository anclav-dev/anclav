//! Profile folders persisted atomically in `<ANCLAV_HOME>/folders.json`,
//! serialized across threads and processes by `<ANCLAV_HOME>/folders.lock`
//! (never inside `locks/`, where profile locks live by profile id).

use std::path::PathBuf;

use anclav_app::{AdapterError, FolderLock, FolderStore};
use anclav_domain::ProfileFolder;

use crate::json;
use crate::layout::Layout;

type Result<T> = std::result::Result<T, AdapterError>;

/// File name inside the data directory (also listed in `footprint.rs`).
pub const FOLDERS_FILE: &str = "folders.json";
/// Held while the folders list changes (`FolderStore::lock`); kept beside
/// `settings.lock` and `secrets.lock`, outside `locks/` to avoid colliding with
/// a profile named `folders`.
const FOLDERS_LOCK_FILE: &str = "folders.lock";

#[derive(Debug, Clone)]
pub struct FsFolderStore {
    layout: Layout,
}

impl FsFolderStore {
    #[must_use]
    pub fn new(layout: Layout) -> Self {
        Self { layout }
    }

    fn file(&self) -> PathBuf {
        self.layout.home().join(FOLDERS_FILE)
    }

    fn lock_file(&self) -> PathBuf {
        self.layout.home().join(FOLDERS_LOCK_FILE)
    }
}

impl FolderStore for FsFolderStore {
    fn list(&self) -> Result<Vec<ProfileFolder>> {
        Ok(json::read(&self.file())?.unwrap_or_default())
    }

    fn save_all(&self, folders: &[ProfileFolder]) -> Result<()> {
        crate::data_format::admit(self.layout.home())?;
        Ok(json::write(&self.file(), &folders)?)
    }

    fn lock(&self) -> Result<FolderLock> {
        Ok(FolderLock::new(json::hold(&self.lock_file(), false)?))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use anclav_domain::{FolderId, FolderName};
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    #[test]
    fn folders_persist_and_reload_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let store = FsFolderStore::new(Layout::new(dir.path()));
        assert!(store.list().unwrap().is_empty());

        let mut rng = StdRng::seed_from_u64(7);
        let a = ProfileFolder::new(
            FolderId::generate(&mut rng),
            FolderName::parse("Work").unwrap(),
            1,
        )
        .unwrap();
        let b = ProfileFolder::new(
            FolderId::generate(&mut rng),
            FolderName::parse("Клиенты").unwrap(),
            4,
        )
        .unwrap();

        store.save_all(&[a.clone(), b.clone()]).unwrap();
        assert_eq!(store.list().unwrap(), vec![a.clone(), b]);

        store.save_all(std::slice::from_ref(&a)).unwrap();
        assert_eq!(store.list().unwrap(), vec![a]);
    }

    #[test]
    fn folder_lock_serializes_concurrent_writers() {
        let dir = tempfile::tempdir().unwrap();
        let store = FsFolderStore::new(Layout::new(dir.path()));
        let guard = store.lock().unwrap();
        assert!(dir.path().join(FOLDERS_LOCK_FILE).is_file());

        let other = store.clone();
        let (tx, rx) = mpsc::channel();
        let handle = std::thread::spawn(move || {
            let _held = other.lock().unwrap();
            let _ = tx.send(());
        });

        assert!(
            rx.recv_timeout(Duration::from_millis(80)).is_err(),
            "second thread must wait while folder lock is held"
        );
        drop(guard);
        rx.recv_timeout(Duration::from_secs(2))
            .expect("second thread acquires lock once dropped");
        handle.join().unwrap();
    }
}
