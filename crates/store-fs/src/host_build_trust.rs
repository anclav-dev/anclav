//! Persistent `Script-Gated` host build approval store ([ADR 0030]).
//!
//! Stores approved build-script SHA-256 digests per `(ProfileId, ProjectName)`
//! atomically in `<ANCLAV_HOME>/host-build-trust.json` (`0o600`, temp/fsync/rename),
//! serialized across threads and processes by `<ANCLAV_HOME>/host-build-trust.lock`
//! (kept outside `locks/` so it can never collide with a profile id lock).
//! Never stores host secrets, file contents, or host filesystem paths.

use std::collections::BTreeMap;
use std::path::PathBuf;

use anclav_app::{AdapterError, HostBuildApproval, HostBuildTrustLock, HostBuildTrustStore};
use anclav_domain::ProfileId;
use serde::{Deserialize, Serialize};

use crate::json;
use crate::layout::Layout;

type Result<T> = std::result::Result<T, AdapterError>;

/// File name inside the data directory (also listed in `footprint.rs`).
pub const HOST_BUILD_TRUST_FILE: &str = "host-build-trust.json";
/// Held while host-build approvals change (`HostBuildTrustStore::lock`); kept
/// beside `settings.lock` and `folders.lock`, outside `locks/` to avoid
/// colliding with a profile id named `host-build-trust`.
pub const HOST_BUILD_TRUST_LOCK_FILE: &str = "host-build-trust.lock";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct StoredApproval {
    digest: String,
    approved_at: u64,
    #[serde(default)]
    scripts: BTreeMap<String, String>,
}

impl From<&HostBuildApproval> for StoredApproval {
    fn from(value: &HostBuildApproval) -> Self {
        Self {
            digest: value.digest.clone(),
            approved_at: value.approved_at,
            scripts: value.scripts.clone(),
        }
    }
}

impl From<StoredApproval> for HostBuildApproval {
    fn from(value: StoredApproval) -> Self {
        Self {
            digest: value.digest,
            approved_at: value.approved_at,
            scripts: value.scripts,
        }
    }
}

type TrustTable = BTreeMap<String, BTreeMap<String, StoredApproval>>;

/// File-backed `Script-Gated` approval store under `ANCLAV_HOME`.
#[derive(Debug, Clone)]
pub struct FsHostBuildTrustStore {
    layout: Layout,
}

impl FsHostBuildTrustStore {
    #[must_use]
    pub fn new(layout: Layout) -> Self {
        Self { layout }
    }

    fn file(&self) -> PathBuf {
        self.layout.home().join(HOST_BUILD_TRUST_FILE)
    }

    fn lock_file(&self) -> PathBuf {
        self.layout.home().join(HOST_BUILD_TRUST_LOCK_FILE)
    }

    fn read_table(&self) -> Result<TrustTable> {
        Ok(json::read(&self.file())?.unwrap_or_default())
    }

    fn write_table(&self, table: &TrustTable) -> Result<()> {
        crate::data_format::admit(self.layout.home())?;
        Ok(json::write(&self.file(), table)?)
    }
}

impl HostBuildTrustStore for FsHostBuildTrustStore {
    fn get(&self, profile: &ProfileId, project: &str) -> Result<Option<HostBuildApproval>> {
        let table = self.read_table()?;
        Ok(table
            .get(profile.as_str())
            .and_then(|projects| projects.get(project))
            .cloned()
            .map(HostBuildApproval::from))
    }

    fn set(&self, profile: &ProfileId, project: &str, approval: &HostBuildApproval) -> Result<()> {
        let mut table = self.read_table()?;
        table
            .entry(profile.as_str().to_owned())
            .or_default()
            .insert(project.to_owned(), StoredApproval::from(approval));
        self.write_table(&table)
    }

    fn revoke(&self, profile: &ProfileId, project: &str) -> Result<bool> {
        let mut table = self.read_table()?;
        let removed = table
            .get_mut(profile.as_str())
            .is_some_and(|projects| projects.remove(project).is_some());
        if !removed {
            return Ok(false);
        }
        if table.get(profile.as_str()).is_some_and(BTreeMap::is_empty) {
            table.remove(profile.as_str());
        }
        self.write_table(&table)?;
        Ok(true)
    }

    fn revoke_profile(&self, profile: &ProfileId) -> Result<()> {
        let mut table = self.read_table()?;
        if table.remove(profile.as_str()).is_some() {
            self.write_table(&table)?;
        }
        Ok(())
    }

    fn lock(&self) -> Result<HostBuildTrustLock> {
        Ok(HostBuildTrustLock::new(json::hold(&self.lock_file(), false)?))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::mpsc;
    use std::time::Duration;

    use anclav_app::ProfileStore;
    use anclav_domain::ProfileId;

    use super::*;
    use crate::profiles::FsProfiles;

    const DIGEST_A: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    const DIGEST_B: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

    #[test]
    fn approvals_persist_atomically_with_private_permissions() {
        let dir = tempfile::tempdir().unwrap();
        let store = FsHostBuildTrustStore::new(Layout::new(dir.path()));
        let p1 = ProfileId::try_from("mac-dev").unwrap();
        let p2 = ProfileId::try_from("other").unwrap();

        assert!(store.get(&p1, "app").unwrap().is_none());
        // No-op revoke never creates the file on disk.
        assert!(!store.revoke(&p1, "app").unwrap());
        assert!(!dir.path().join(HOST_BUILD_TRUST_FILE).exists());

        let approval_a = HostBuildApproval {
            digest: DIGEST_A.into(),
            approved_at: 1_733_976_309,
            scripts: BTreeMap::from([
                ("Cargo.toml".into(), DIGEST_A.into()),
                ("build.rs".into(), DIGEST_B.into()),
            ]),
        };
        let approval_b = HostBuildApproval {
            digest: DIGEST_B.into(),
            approved_at: 1_733_976_400,
            scripts: BTreeMap::from([("Package.swift".into(), DIGEST_B.into())]),
        };

        {
            let _lock = store.lock().unwrap();
            store.set(&p1, "app", &approval_a).unwrap();
            store.set(&p1, "tool", &approval_b).unwrap();
            store.set(&p2, "app", &approval_b).unwrap();
        }

        let trust_path = dir.path().join(HOST_BUILD_TRUST_FILE);
        let mode = fs::metadata(&trust_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "trust store must be owner-only 0600");

        let raw = fs::read_to_string(&trust_path).unwrap();
        assert!(raw.contains(DIGEST_A));
        assert!(raw.contains("\"approved_at\""));
        assert!(raw.contains("\"scripts\""));

        assert_eq!(store.get(&p1, "app").unwrap(), Some(approval_a));
        assert_eq!(store.get(&p1, "tool").unwrap(), Some(approval_b.clone()));
        assert_eq!(store.get(&p2, "app").unwrap(), Some(approval_b.clone()));

        assert!(store.revoke(&p1, "app").unwrap());
        assert!(store.get(&p1, "app").unwrap().is_none());
        assert!(store.get(&p1, "tool").unwrap().is_some());

        store.revoke_profile(&p1).unwrap();
        assert!(store.get(&p1, "tool").unwrap().is_none());
        assert_eq!(store.get(&p2, "app").unwrap(), Some(approval_b));
    }

    #[test]
    fn trust_lock_serializes_concurrent_writers() {
        let dir = tempfile::tempdir().unwrap();
        let store = FsHostBuildTrustStore::new(Layout::new(dir.path()));
        let guard = store.lock().unwrap();
        assert!(dir.path().join(HOST_BUILD_TRUST_LOCK_FILE).is_file());

        let other = store.clone();
        let (tx, rx) = mpsc::channel();
        let handle = std::thread::spawn(move || {
            let _held = other.lock().unwrap();
            let _ = tx.send(());
        });

        assert!(
            rx.recv_timeout(Duration::from_millis(80)).is_err(),
            "second thread must wait while host-build trust lock is held"
        );
        drop(guard);
        rx.recv_timeout(Duration::from_secs(2))
            .expect("second thread acquires trust lock once dropped");
        handle.join().unwrap();
    }

    #[test]
    fn trust_lock_never_collides_with_a_profile_named_host_build_trust() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let trust = FsHostBuildTrustStore::new(layout.clone());
        let profiles = FsProfiles::new(layout);
        let id = ProfileId::try_from("host-build-trust").unwrap();

        let _trust_lock = trust.lock().unwrap();
        let _profile_lock = profiles.lock(&id).unwrap();
    }
}
