//! Recover a plain disk before snapshot cleanup can see the new container.

use std::fs::{self, OpenOptions};
use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use anclav_domain::{ProfileId, SnapshotId};

use super::{BACKUP_PREFIX, DISK_FILE, FsSnapshots, Result, reject_symlink, sync_path};
use crate::local_crypt::VAULT_BUNDLE;

/// Recover the plain disk before a new container can hide an interrupted restore.
/// Also refuses profiles with unapplied `pending-data.tar.gz` so plaintext imported
/// `$HOME` data is never stranded outside the encrypted container.
pub(super) fn recover_before_encryption(store: &FsSnapshots, id: &ProfileId) -> Result<()> {
    let dir = &store.layout.profile(id);
    reject_symlink(dir)?;
    match fs::symlink_metadata(dir.join(crate::bundle::PENDING_USER_DATA_FILE)) {
        Ok(_) => {
            return Err(
                "this profile has pending imported user data; start the profile once before encrypting so its data is stored inside the encrypted disk"
                    .into(),
            );
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let live = dir.join(DISK_FILE);
    match fs::symlink_metadata(&live) {
        Ok(meta) if meta.is_file() && meta.len() > 0 => return Ok(()),
        Ok(meta) if meta.is_file() => {}
        Ok(_) => return Err("expected a regular file at disk.raw".into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    // Encryption discards all remaining backups on success. Never guess
    // which one to keep, or mistake a read error for a never-booted disk.
    let mut backup = None;
    let mut staged = false;
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        staged |= name.as_encoded_bytes().starts_with(b".restore-");
        if !name.as_encoded_bytes().starts_with(BACKUP_PREFIX.as_bytes()) {
            continue;
        }
        if backup.is_some() || !entry.file_type()?.is_file() {
            return Err("cannot identify a single regular disk backup after snapshot restore".into());
        }
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(entry.path())?;
        let meta = file.metadata()?;
        if !meta.is_file() {
            return Err("cannot identify a single regular disk backup after snapshot restore".into());
        }
        if meta.len() == 0 {
            return Err("empty disk backup after snapshot restore".into());
        }
        backup = Some(entry.path());
    }
    if let Some(path) = backup {
        fs::rename(path, live)?;
        sync_path(dir)?;
    } else if staged || has_snapshot(&store.layout.snapshots(id))? {
        return Err("disk.raw is missing or empty. Restore a snapshot before encrypting this profile".into());
    }
    Ok(())
}

// The user-facing list skips unreadable entries. Here even a snapshot
// with unreadable metadata means the profile has had a disk before.
fn has_snapshot(root: &Path) -> Result<bool> {
    reject_symlink(root)?;
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.into()),
    };
    for entry in entries {
        if entry?
            .file_name()
            .to_str()
            .is_some_and(|name| SnapshotId::try_from(name).is_ok())
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// A restore swaps the live disk out to `.pre-restore-backup-*` and the
/// snapshot's copy in with two renames; one cut short between them (a crash, a
/// power loss) leaves no live disk. The backup goes back in place: the machine
/// boots as it was before the restore, never on a fresh empty disk. Run under
/// the profile's lock (every restore holds it); `true` when it put one back.
pub(crate) fn undo_interrupted_restore(profile_dir: &Path) -> Result<bool> {
    reject_symlink(profile_dir)?;
    if has_any_live_disk(profile_dir) {
        return Ok(false);
    }
    let entries = match fs::read_dir(profile_dir) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.into()),
    };
    let mut candidate = None;
    for entry in entries {
        let entry = entry?;
        if !entry
            .file_name()
            .as_encoded_bytes()
            .starts_with(BACKUP_PREFIX.as_bytes())
        {
            continue;
        }
        let meta = fs::symlink_metadata(entry.path())?;
        if candidate.is_some() || !(meta.is_dir() || (meta.is_file() && meta.len() > 0)) {
            return Err("cannot identify a single usable restore backup".into());
        }
        candidate = Some((meta.is_dir(), entry.path()));
    }
    let Some((is_bundle, backup)) = candidate else {
        return Ok(false);
    };
    let live = profile_dir.join(if is_bundle { VAULT_BUNDLE } else { DISK_FILE });
    match fs::symlink_metadata(&live) {
        Ok(meta) if !is_bundle && meta.is_file() && meta.len() == 0 => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
        Ok(_) => return Err("unexpected restore destination".into()),
    }
    fs::rename(backup, live)?;
    sync_path(profile_dir)?;
    Ok(true)
}

pub(super) fn has_any_live_disk(profile_dir: &Path) -> bool {
    let raw_ok = fs::symlink_metadata(profile_dir.join(DISK_FILE))
        .is_ok_and(|m| !m.file_type().is_symlink() && m.is_file() && m.len() > 0);
    let enc_ok = fs::symlink_metadata(profile_dir.join(VAULT_BUNDLE))
        .is_ok_and(|m| !m.file_type().is_symlink() && m.is_dir());
    raw_ok || enc_ok
}

#[cfg(test)]
mod tests {
    use std::fs;

    use anclav_app::{MachineDisks, SnapshotStore};
    use anclav_domain::{ProfileId, SnapshotId};

    use super::undo_interrupted_restore;
    use crate::disks::{DISK_FILE, ENCRYPTED_DISK_FILE, FsDisks};
    use crate::layout::Layout;
    use crate::local_crypt::VAULT_BUNDLE;
    use crate::snapshots::FsSnapshots;

    #[test]
    fn encrypt_after_interrupted_restore_preserves_the_original_disk() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let id = ProfileId::try_from("interrupted").unwrap();
        let profile = layout.profile(&id);
        let mount = dir.path().join("mnt");
        fs::create_dir_all(&profile).unwrap();
        fs::create_dir(&mount).unwrap();
        let snapshots = FsSnapshots::new(layout.clone());
        let disks = FsDisks::new(layout);

        // A crash between the two restore renames leaves only these two files.
        let backup = profile.join(".pre-restore-backup-1");
        let staged = profile.join(".restore-1");
        fs::write(&backup, b"unsaved work").unwrap();
        fs::write(&staged, b"older snapshot").unwrap();

        snapshots.recover_before_encryption(&id).unwrap();
        assert_eq!(fs::read(profile.join(DISK_FILE)).unwrap(), b"unsaved work");
        assert!(staged.exists());
        fs::create_dir(profile.join(VAULT_BUNDLE)).unwrap();
        if disks.copy_to_encrypted_dir(&id, &mount).unwrap() {
            disks.remove_unencrypted_disk(&id).unwrap();
        }
        snapshots.purge_stale_temp_dirs(&id).unwrap();
        assert!(!backup.exists());
        assert!(!staged.exists());
        assert_eq!(
            fs::read(mount.join(ENCRYPTED_DISK_FILE)).unwrap(),
            b"unsaved work"
        );
    }

    #[test]
    fn encryption_refuses_ambiguous_or_symlink_backups_without_removing_them() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let id = ProfileId::try_from("ambiguous").unwrap();
        let profile = layout.profile(&id);
        fs::create_dir_all(&profile).unwrap();
        let snapshots = FsSnapshots::new(layout);
        let first = profile.join(".pre-restore-backup-1");
        let second = profile.join(".pre-restore-backup-2");
        fs::write(&first, b"one").unwrap();
        fs::write(&second, b"two").unwrap();
        assert!(snapshots.recover_before_encryption(&id).is_err());
        assert_eq!(fs::read(&first).unwrap(), b"one");
        assert_eq!(fs::read(&second).unwrap(), b"two");

        fs::remove_file(&first).unwrap();
        let target = dir.path().join("outside");
        fs::rename(&second, &target).unwrap();
        std::os::unix::fs::symlink(&target, &first).unwrap();
        assert!(snapshots.recover_before_encryption(&id).is_err());
        assert!(first.is_symlink());
        assert!(!profile.join(DISK_FILE).exists());
        assert_eq!(fs::read(target).unwrap(), b"two");
    }

    #[test]
    fn empty_live_disk_recovers_once_before_container_creation() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let id = ProfileId::try_from("retry").unwrap();
        let profile = layout.profile(&id);
        fs::create_dir_all(&profile).unwrap();
        let snapshots = FsSnapshots::new(layout);
        let live = profile.join(DISK_FILE);
        let backup = profile.join(".pre-restore-backup-1");
        let staged = profile.join(".restore-1");
        fs::write(&live, []).unwrap();
        fs::write(&staged, b"older").unwrap();
        fs::write(&backup, []).unwrap();
        assert!(snapshots.recover_before_encryption(&id).is_err());
        assert!(backup.exists());
        fs::write(&backup, b"current").unwrap();
        for _ in 0..2 {
            snapshots.recover_before_encryption(&id).unwrap();
            assert_eq!(fs::read(&live).unwrap(), b"current");
            assert_eq!(fs::read(&staged).unwrap(), b"older");
        }
    }

    #[test]
    fn completed_restore_keeps_the_live_disk_over_a_stale_backup() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let id = ProfileId::try_from("completed").unwrap();
        let profile = layout.profile(&id);
        fs::create_dir_all(&profile).unwrap();
        let live = profile.join(DISK_FILE);
        let backup = profile.join(".pre-restore-backup-1");
        fs::write(&live, b"restored").unwrap();
        fs::write(&backup, b"previous").unwrap();
        FsSnapshots::new(layout).recover_before_encryption(&id).unwrap();
        assert_eq!(fs::read(live).unwrap(), b"restored");
        assert_eq!(fs::read(backup).unwrap(), b"previous");
    }

    #[test]
    fn encryption_preserves_the_last_snapshot_when_the_live_disk_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let id = ProfileId::try_from("missing").unwrap();
        let profile = layout.profile(&id);
        fs::create_dir_all(&profile).unwrap();
        let live = profile.join(DISK_FILE);
        fs::write(&live, b"last copy").unwrap();
        let root = layout.snapshots(&id);
        let snapshots = FsSnapshots::new(layout);
        let snap = SnapshotId::try_from("s-1000-aaaaaaaa").unwrap();
        snapshots.create(&id, &snap, "saved", 1000, false).unwrap();
        fs::remove_file(&live).unwrap();

        assert!(snapshots.recover_before_encryption(&id).is_err());
        let saved = root.join(snap.as_str()).join(DISK_FILE);
        assert_eq!(fs::read(&saved).unwrap(), b"last copy");
        assert!(!live.exists());

        fs::remove_file(root.join(snap.as_str()).join(super::super::META_FILE)).unwrap();
        assert!(snapshots.list(&id).unwrap().is_empty());
        assert!(snapshots.recover_before_encryption(&id).is_err());
    }

    #[test]
    fn an_unbooted_profile_can_encrypt_but_a_staged_restore_is_preserved() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let id = ProfileId::try_from("fresh").unwrap();
        let profile = layout.profile(&id);
        let snapshots = FsSnapshots::new(layout);
        // Profile directory may not exist yet for a never-booted profile.
        snapshots.recover_before_encryption(&id).unwrap();

        fs::create_dir_all(&profile).unwrap();
        snapshots.recover_before_encryption(&id).unwrap();

        let staged = profile.join(".restore-1");
        fs::write(&staged, b"staged").unwrap();
        assert!(snapshots.recover_before_encryption(&id).is_err());
        assert_eq!(fs::read(staged).unwrap(), b"staged");
    }

    #[test]
    fn undo_interrupted_restore_rejects_symlink_profile_dir() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real");
        let link = dir.path().join("link");
        fs::create_dir_all(&real).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert!(undo_interrupted_restore(&link).is_err());
    }

    #[test]
    fn recover_before_encryption_refuses_pending_user_data_and_has_disk_recovers_backup() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let id = ProfileId::try_from("pending-enc").unwrap();
        let profile = layout.profile(&id);
        fs::create_dir_all(&profile).unwrap();
        fs::write(profile.join(crate::bundle::PENDING_USER_DATA_FILE), b"tar-gz").unwrap();

        let snapshots = FsSnapshots::new(layout.clone());
        let err = snapshots.recover_before_encryption(&id).unwrap_err();
        assert!(err.to_string().contains("start the profile once before encrypting"), "{err}");

        // Interrupted restore backup is recovered by `has_disk` before checking disk presence.
        let rec_id = ProfileId::try_from("rec-snap").unwrap();
        let rec_dir = layout.profile(&rec_id);
        fs::create_dir_all(&rec_dir).unwrap();
        fs::write(rec_dir.join(".pre-restore-backup-1"), b"live-data").unwrap();
        assert!(snapshots.has_disk(&rec_id, false).unwrap());
        assert_eq!(fs::read(rec_dir.join(DISK_FILE)).unwrap(), b"live-data");
    }
}
