//! APFS Copy-on-Write disk snapshots under `<profile_dir>/snapshots/<snapshot_id>/`.
//!
//! Security and crash-safety invariants:
//! - Symlinks are rejected on every source, destination, staging, and bundle path.
//! - Directories are `0o700`, files are `0o600`, and every snapshot artifact is excluded
//!   from Time Machine backups.
//! - `create` stages into `.creating-<id>-*`, syncs, and atomically renames to `<id>`.
//! - `restore` clones to `.restore-<id>-*`, syncs, swaps live -> `.pre-restore-backup-*`,
//!   moves `.restore-*` -> live, rolls back if that rename fails, and removes the backup
//!   only after the new live disk is in place.

#[path = "snapshots_clone.rs"]
mod clone;

use std::fs::{self, DirBuilder, File};
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use anclav_app::SnapshotStore;
use anclav_domain::{ProfileId, SnapshotId, SnapshotMeta};

use self::clone::{
    Result, cow_clone_bundle, ensure_absent, ensure_private_dir, reject_symlink, remove_path_best_effort,
    swap_restored_in_place,
};
pub(crate) use self::clone::{cow_clone_file, sync_path};
use crate::backup;
use crate::disks::{DISK_FILE, allocated_bytes};
use crate::json::{self, PRIVATE_DIR};
use crate::layout::Layout;
use crate::local_crypt::{VAULT_BUNDLE, bundle_allocated_bytes};

/// Metadata file inside each committed snapshot directory.
const META_FILE: &str = "meta.json";
/// Process-wide sequence number for unique staging/backup sibling names.
static STAGING_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone)]
pub struct FsSnapshots {
    layout: Layout,
}

impl FsSnapshots {
    pub fn new(layout: Layout) -> Self {
        Self { layout }
    }

    fn payload_name(encrypted: bool) -> &'static str {
        if encrypted { VAULT_BUNDLE } else { DISK_FILE }
    }

    fn live_path(&self, id: &ProfileId, encrypted: bool) -> PathBuf {
        self.layout.profile(id).join(Self::payload_name(encrypted))
    }
}

fn unique_tag() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let seq = STAGING_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{}-{nanos:x}-{seq}", std::process::id())
}

fn read_snapshot_meta(snap_dir: &Path, expected_id: &SnapshotId) -> Result<Option<SnapshotMeta>> {
    reject_symlink(snap_dir)?;
    let meta_path = snap_dir.join(META_FILE);
    reject_symlink(&meta_path)?;
    let Some(meta) = json::read::<SnapshotMeta>(&meta_path)? else {
        return Ok(None);
    };
    if meta.id != *expected_id {
        return Ok(None);
    }
    let payload = snap_dir.join(FsSnapshots::payload_name(meta.encrypted));
    match fs::symlink_metadata(&payload) {
        Ok(m) if !m.file_type().is_symlink() && (if meta.encrypted { m.is_dir() } else { m.is_file() }) => {
            Ok(Some(meta))
        }
        _ => Ok(None),
    }
}

impl SnapshotStore for FsSnapshots {
    fn list(&self, id: &ProfileId) -> Result<Vec<SnapshotMeta>> {
        let root = self.layout.snapshots(id);
        reject_symlink(&self.layout.profile(id))?;
        reject_symlink(&root)?;
        let entries = match fs::read_dir(&root) {
            Ok(e) => e,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        let mut out = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name_str) = name.to_str() else {
                continue;
            };
            if name_str.starts_with('.') {
                continue;
            }
            let Ok(snap_id) = SnapshotId::try_from(name_str) else {
                continue;
            };
            let path = entry.path();
            if let Ok(Some(meta)) = read_snapshot_meta(&path, &snap_id) {
                out.push(meta);
            }
        }
        out.sort_by(|a, b| {
            b.created_at_secs
                .cmp(&a.created_at_secs)
                .then_with(|| b.id.cmp(&a.id))
        });
        Ok(out)
    }

    fn get(&self, id: &ProfileId, snapshot_id: &SnapshotId) -> Result<Option<SnapshotMeta>> {
        reject_symlink(&self.layout.profile(id))?;
        let root = self.layout.snapshots(id);
        reject_symlink(&root)?;
        let snap_dir = root.join(snapshot_id.as_str());
        let meta = read_snapshot_meta(&snap_dir, snapshot_id)?;
        if let Some(raw) = meta.as_ref().filter(|m| !m.encrypted) {
            // Reject known damage before creating a backup. Recheck when copying.
            clone::check_disk_len(&snap_dir.join(DISK_FILE), raw.logical_bytes)?;
        }
        Ok(meta)
    }

    fn has_disk(&self, id: &ProfileId, encrypted: bool) -> Result<bool> {
        reject_symlink(&self.layout.profile(id))?;
        let live = self.live_path(id, encrypted);
        match fs::symlink_metadata(&live) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e.into()),
            Ok(meta) if meta.file_type().is_symlink() => {
                Err(format!("refusing symlink at {}", live.display()).into())
            }
            Ok(meta) => Ok(if encrypted { meta.is_dir() } else { meta.is_file() }),
        }
    }

    fn create(
        &self,
        id: &ProfileId,
        snapshot_id: &SnapshotId,
        name: &str,
        created_at_secs: u64,
        encrypted: bool,
    ) -> Result<SnapshotMeta> {
        let profile_dir = self.layout.profile(id);
        ensure_private_dir(&profile_dir)?;
        let snapshots_root = self.layout.snapshots(id);
        ensure_private_dir(&snapshots_root)?;
        let _ = backup::exclude(&snapshots_root);

        let final_dir = snapshots_root.join(snapshot_id.as_str());
        reject_symlink(&final_dir)?;
        if final_dir.exists() {
            return Err(format!("snapshot {snapshot_id} already exists").into());
        }

        let live = self.live_path(id, encrypted);
        let staging = snapshots_root.join(format!(".creating-{}-{}", snapshot_id.as_str(), unique_tag()));
        ensure_absent(&staging)?;
        DirBuilder::new().mode(PRIVATE_DIR).create(&staging)?;
        let _ = backup::exclude(&staging);

        let result: Result<SnapshotMeta> = (|| {
            let dst_payload = staging.join(Self::payload_name(encrypted));
            let (size_bytes, logical_bytes) = if encrypted {
                cow_clone_bundle(&live, &dst_payload)?;
                (bundle_allocated_bytes(&dst_payload)?, None)
            } else {
                let len = fs::symlink_metadata(&live)?.len();
                let copied = clone::clone_raw_disk(&live, &dst_payload, len)?;
                (allocated_bytes(&copied), Some(len))
            };
            let meta = SnapshotMeta {
                id: snapshot_id.clone(),
                name: name.to_owned(),
                created_at_secs,
                encrypted,
                size_bytes,
                logical_bytes,
            };
            let meta_path = staging.join(META_FILE);
            json::write(&meta_path, &meta)?;
            let _ = backup::exclude(&meta_path);
            let _ = File::open(&staging).and_then(|d| d.sync_all());
            fs::rename(&staging, &final_dir)?;
            let _ = backup::exclude(&final_dir);
            Ok(meta)
        })();

        if result.is_err() {
            remove_path_best_effort(&staging);
        }
        result
    }

    fn restore(
        &self,
        id: &ProfileId,
        snapshot_id: &SnapshotId,
        encrypted: bool,
        backup: Option<&SnapshotMeta>,
    ) -> Result<()> {
        let profile_dir = self.layout.profile(id);
        reject_symlink(&profile_dir)?;
        let snapshots_root = self.layout.snapshots(id);
        reject_symlink(&snapshots_root)?;
        let snap_dir = snapshots_root.join(snapshot_id.as_str());
        reject_symlink(&snap_dir)?;

        let snap_payload = snap_dir.join(Self::payload_name(encrypted));
        let live = self.live_path(id, encrypted);
        let tag = unique_tag();
        let staged = profile_dir.join(format!(".restore-{}-{tag}", snapshot_id.as_str()));
        let pre_backup = profile_dir.join(format!(".pre-restore-backup-{tag}"));

        let clone_res = if encrypted {
            cow_clone_bundle(&snap_payload, &staged)
        } else {
            let meta = read_snapshot_meta(&snap_dir, snapshot_id)?
                .filter(|m| !m.encrypted)
                .ok_or("missing or invalid disk snapshot metadata")?;
            let len = match meta.logical_bytes {
                Some(len) => len,
                None => clone::legacy_disk_len(&snap_payload, &live, backup)?,
            };
            clone::clone_raw_disk(&snap_payload, &staged, len).map(|_| ())
        };
        if let Err(err) = clone_res {
            remove_path_best_effort(&staged);
            return Err(err);
        }
        if let Some(saved) = backup
            && let Err(err) = clone::verify_backup(&snapshots_root, &live, saved)
        {
            remove_path_best_effort(&staged);
            return Err(err);
        }
        swap_restored_in_place(&live, &staged, &pre_backup, |from, to| fs::rename(from, to))
    }

    fn delete(&self, id: &ProfileId, snapshot_id: &SnapshotId) -> Result<bool> {
        let profile_dir = self.layout.profile(id);
        reject_symlink(&profile_dir)?;
        let snapshots_root = self.layout.snapshots(id);
        reject_symlink(&snapshots_root)?;
        let snap_dir = snapshots_root.join(snapshot_id.as_str());
        match fs::symlink_metadata(&snap_dir) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(e.into()),
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(format!("refusing symlink at {}", snap_dir.display()).into());
            }
            Ok(meta) if !meta.is_dir() => {
                return Err(format!("{} is not a snapshot directory", snap_dir.display()).into());
            }
            Ok(_) => {}
        }
        let deleting = snapshots_root.join(format!(".deleting-{}-{}", snapshot_id.as_str(), unique_tag()));
        ensure_absent(&deleting)?;
        fs::rename(&snap_dir, &deleting)?;
        fs::remove_dir_all(&deleting)?;
        Ok(true)
    }

    fn purge_stale_temp_dirs(&self, id: &ProfileId) -> Result<()> {
        let profile_dir = self.layout.profile(id);
        reject_symlink(&profile_dir)?;
        let snapshots_root = self.layout.snapshots(id);
        reject_symlink(&snapshots_root)?;
        let mut errors = Vec::new();
        purge_matching_entries(
            &snapshots_root,
            |n| n.starts_with(".creating-") || n.starts_with(".deleting-"),
            &mut errors,
        )?;
        undo_interrupted_restore(&profile_dir)?;
        let has_live = has_any_live_disk(&profile_dir);
        purge_matching_entries(
            &profile_dir,
            |n| n.starts_with(".restore-") || (has_live && n.starts_with(".pre-restore-backup-")),
            &mut errors,
        )?;
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join("; ").into())
        }
    }
}

/// A restore swaps the live disk out to `.pre-restore-backup-*` and the
/// snapshot's copy in with two renames; one cut short between them (a crash, a
/// power loss) leaves no live disk. The backup goes back in place: the machine
/// boots as it was before the restore, never on a fresh empty disk. Run under
/// the profile's lock (every restore holds it); `true` when it put one back.
pub(crate) fn undo_interrupted_restore(profile_dir: &Path) -> io::Result<bool> {
    if has_any_live_disk(profile_dir) {
        return Ok(false);
    }
    let entries = match fs::read_dir(profile_dir) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    let newest = entries
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| n.starts_with(".pre-restore-backup-"))
        })
        .filter_map(|e| {
            let meta = fs::symlink_metadata(e.path()).ok()?;
            (!meta.file_type().is_symlink()).then(|| (meta.modified().ok(), meta.is_dir(), e.path()))
        })
        .max_by_key(|(modified, _, _)| *modified);
    let Some((_, is_bundle, backup)) = newest else {
        return Ok(false);
    };
    let live = profile_dir.join(if is_bundle { VAULT_BUNDLE } else { DISK_FILE });
    fs::rename(backup, live)?;
    sync_path(profile_dir)?;
    Ok(true)
}

fn has_any_live_disk(profile_dir: &Path) -> bool {
    let raw_ok = fs::symlink_metadata(profile_dir.join(DISK_FILE))
        .is_ok_and(|m| !m.file_type().is_symlink() && m.is_file());
    let enc_ok = fs::symlink_metadata(profile_dir.join(VAULT_BUNDLE))
        .is_ok_and(|m| !m.file_type().is_symlink() && m.is_dir());
    raw_ok || enc_ok
}

fn purge_matching_entries(
    dir: &Path,
    match_name: impl Fn(&str) -> bool,
    errors: &mut Vec<String>,
) -> Result<()> {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    for entry in entries {
        let entry = match entry {
            Ok(e) => e,
            Err(err) => {
                errors.push(err.to_string());
                continue;
            }
        };
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if !match_name(name_str) {
            continue;
        }
        let path = entry.path();
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(err) => errors.push(format!("{}: {err}", path.display())),
            Ok(meta) if meta.file_type().is_symlink() => {
                errors.push(format!("refusing symlink at {}", path.display()));
            }
            Ok(meta) if meta.is_dir() => {
                if let Err(err) = fs::remove_dir_all(&path) {
                    errors.push(format!("{}: {err}", path.display()));
                }
            }
            Ok(_) => {
                if let Err(err) = fs::remove_file(&path) {
                    errors.push(format!("{}: {err}", path.display()));
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "snapshots_tests.rs"]
mod tests;
