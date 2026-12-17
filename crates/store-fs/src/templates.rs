//! User profile templates persisted atomically in `<ANCLAV_HOME>/templates.json`,
//! serialized across threads and processes by `<ANCLAV_HOME>/templates.lock`
//! (never inside `locks/`, where profile locks live by profile id).

use std::fs;
use std::io;
use std::path::PathBuf;

use anclav_app::{AdapterError, TemplateLock, TemplateStore};
use anclav_domain::ProfileTemplate;

use crate::json;
use crate::layout::Layout;

type Result<T> = std::result::Result<T, AdapterError>;

/// File name inside the data directory (also listed in `footprint.rs`).
pub const TEMPLATES_FILE: &str = "templates.json";
/// Held while the templates list changes (`TemplateStore::lock`); kept beside
/// `settings.lock` and `folders.lock`, outside `locks/` to avoid colliding with
/// a profile named `templates`.
const TEMPLATES_LOCK_FILE: &str = "templates.lock";

#[derive(Debug, Clone)]
pub struct FsTemplateStore {
    layout: Layout,
}

impl FsTemplateStore {
    #[must_use]
    pub fn new(layout: Layout) -> Self {
        Self { layout }
    }

    fn file(&self) -> PathBuf {
        self.layout.home().join(TEMPLATES_FILE)
    }

    fn lock_file(&self) -> PathBuf {
        self.layout.home().join(TEMPLATES_LOCK_FILE)
    }
}

impl TemplateStore for FsTemplateStore {
    fn list(&self) -> Result<Vec<ProfileTemplate>> {
        let path = self.file();
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "templates file must not be a symlink",
                )
                .into());
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        }
        Ok(json::read(&path)?.unwrap_or_default())
    }

    fn save_all(&self, templates: &[ProfileTemplate]) -> Result<()> {
        crate::data_format::admit(self.layout.home())?;
        Ok(json::write(&self.file(), &templates)?)
    }

    fn lock(&self) -> Result<TemplateLock> {
        Ok(TemplateLock::new(json::hold(&self.lock_file(), false)?))
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::sync::mpsc;
    use std::time::Duration;

    use anclav_domain::{BrowserOs, Location, Resources, TemplateExit, TemplateId, TemplateName};
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    #[test]
    fn templates_persist_with_private_permissions_and_reload() {
        let dir = tempfile::tempdir().unwrap();
        let store = FsTemplateStore::new(Layout::new(dir.path()));
        assert!(store.list().unwrap().is_empty());

        let mut rng = StdRng::seed_from_u64(19);
        let tpl = ProfileTemplate {
            id: TemplateId::generate(&mut rng),
            name: TemplateName::parse("Isolated").unwrap(),
            location: Location::Local,
            encrypted: false,
            exit: TemplateExit::System,
            resources: Resources {
                cores: 4,
                memory_mib: 8192,
                disk_mib: 65536,
            },
            browser_enabled: true,
            browser_os: Some(BrowserOs::MacOs),
            browser_match_device: true,
            persona_enabled: true,
            agents_enabled: false,
            vault_enabled: true,
        };

        store.save_all(std::slice::from_ref(&tpl)).unwrap();
        let mode = fs::metadata(dir.path().join(TEMPLATES_FILE))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
        assert_eq!(store.list().unwrap(), vec![tpl]);

        store.save_all(&[]).unwrap();
        assert!(store.list().unwrap().is_empty());
    }

    #[test]
    fn template_lock_serializes_concurrent_writers() {
        let dir = tempfile::tempdir().unwrap();
        let store = FsTemplateStore::new(Layout::new(dir.path()));
        let guard = store.lock().unwrap();
        assert!(dir.path().join(TEMPLATES_LOCK_FILE).is_file());

        let other = store.clone();
        let (tx, rx) = mpsc::channel();
        let handle = std::thread::spawn(move || {
            let _held = other.lock().unwrap();
            let _ = tx.send(());
        });

        assert!(
            rx.recv_timeout(Duration::from_millis(80)).is_err(),
            "second thread must wait while template lock is held"
        );
        drop(guard);
        rx.recv_timeout(Duration::from_secs(2))
            .expect("second thread acquires lock once dropped");
        handle.join().unwrap();
    }

    #[test]
    fn template_store_refuses_symlinked_file() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("other.json");
        fs::write(&target, b"[]").unwrap();
        std::os::unix::fs::symlink(&target, dir.path().join(TEMPLATES_FILE)).unwrap();

        let store = FsTemplateStore::new(Layout::new(dir.path()));
        let err = store.list().unwrap_err();
        assert!(err.to_string().contains("symlink"), "{err}");
    }
}
