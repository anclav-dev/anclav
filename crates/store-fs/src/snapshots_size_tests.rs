use super::*;
use std::fs::File;
use std::path::Path;

fn resize(path: &Path, len: u64) {
    File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_len(len)
        .unwrap();
}

#[test]
fn resized_snapshot_never_replaces_the_live_disk() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let id = profile_id("work");
    let profile = layout.profile(&id);
    fs::create_dir_all(&profile).unwrap();
    let live = profile.join(DISK_FILE);
    let snapshots = FsSnapshots::new(layout.clone());
    let sid = snap_id("s-1000-aaaaaaaa");
    let saved = layout.snapshots(&id).join(sid.as_str()).join(DISK_FILE);
    let len = 32 << 20;
    fs::write(&live, b"snapshot").unwrap();
    resize(&live, len);
    let meta = snapshots.create(&id, &sid, "Sparse", 1000, false).unwrap();
    assert_eq!(meta.logical_bytes, Some(len));
    fs::write(&live, b"current data").unwrap();

    // Removing only a trailing hole need not change the allocated byte count.
    for size in [len - (1 << 20), len + 1, 0] {
        resize(&saved, size);
        assert!(
            snapshots.restore(&id, &sid, false, None).is_err(),
            "accepted {size} bytes"
        );
        assert_eq!(fs::read(&live).unwrap(), b"current data");
        assert_eq!(fs::read_dir(&profile).unwrap().count(), 2);
    }
    // A damaged snapshot must remain available for deletion.
    assert_eq!(snapshots.list(&id).unwrap().len(), 1);
    assert!(snapshots.delete(&id, &sid).unwrap());
}

#[test]
fn legacy_snapshot_requires_a_backup_for_nonempty_live_disks() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let id = profile_id("work");
    let sid = snap_id("s-1000-aaaaaaaa");
    let folder = layout.snapshots(&id).join(sid.as_str());
    fs::create_dir_all(&folder).unwrap();
    let snapshots = FsSnapshots::new(layout.clone());
    let live = layout.profile(&id).join(DISK_FILE);
    let saved = folder.join(DISK_FILE);
    fs::write(
        folder.join(META_FILE),
        r#"{"id":"s-1000-aaaaaaaa","name":"Old","created_at_secs":1000,"encrypted":false,"size_bytes":4096}"#,
    )
    .unwrap();
    fs::write(&live, b"live").unwrap();
    for data in [b"".as_slice(), b"cut", b"same", b"larger"] {
        fs::write(&saved, data).unwrap();
        assert!(snapshots.restore(&id, &sid, false, None).is_err());
        assert_eq!(fs::read(&live).unwrap(), b"live");
    }
    let bid = snap_id("s-2000-bbbbbbbb");
    let backup = snapshots.create(&id, &bid, "Backup", 2000, false).unwrap();
    let backup_path = layout.snapshots(&id).join(bid.as_str()).join(DISK_FILE);
    fs::write(&saved, b"").unwrap();
    assert!(snapshots.restore(&id, &sid, false, Some(&backup)).is_err());
    fs::write(&saved, b"old").unwrap();
    resize(&backup_path, 1);
    assert!(snapshots.restore(&id, &sid, false, Some(&backup)).is_err());
    assert_eq!(fs::read(&live).unwrap(), b"live");
    fs::write(&backup_path, b"live").unwrap();
    snapshots.restore(&id, &sid, false, Some(&backup)).unwrap();
    assert_eq!(fs::read(&live).unwrap(), b"old");
    snapshots.restore(&id, &bid, false, None).unwrap();
    assert_eq!(fs::read(&live).unwrap(), b"live");

    fs::write(&saved, b"good").unwrap();
    fs::remove_file(&live).unwrap();
    let empty = dir.path().join("empty");
    File::create(&empty).unwrap();
    std::os::unix::fs::symlink(&empty, &live).unwrap();
    assert!(snapshots.restore(&id, &sid, false, None).is_err());
    assert!(live.is_symlink());
    fs::remove_file(&live).unwrap();
    fs::create_dir(&live).unwrap();
    assert!(snapshots.restore(&id, &sid, false, None).is_err());
    assert!(live.is_dir());
    fs::remove_dir(&live).unwrap();
    fs::write(&live, b"live").unwrap();
    resize(&live, 1);
    assert!(snapshots.restore(&id, &sid, false, None).is_err());
    assert_eq!(fs::read(&live).unwrap(), b"l");
    resize(&live, 0);
    snapshots.restore(&id, &sid, false, None).unwrap();
    assert_eq!(fs::read(&live).unwrap(), b"good");
    fs::remove_file(&live).unwrap();
    snapshots.restore(&id, &sid, false, None).unwrap();
    assert_eq!(fs::read(&live).unwrap(), b"good");
}

#[test]
fn recorded_length_allows_restore_after_the_live_disk_grows() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let id = profile_id("work");
    let sid = snap_id("s-1000-aaaaaaaa");
    let live = layout.profile(&id).join(DISK_FILE);
    fs::create_dir_all(layout.profile(&id)).unwrap();
    let snapshots = FsSnapshots::new(layout.clone());

    File::create(&live).unwrap();
    assert!(snapshots.create(&id, &sid, "Empty", 1000, false).is_err());
    assert_eq!(fs::read_dir(layout.snapshots(&id)).unwrap().count(), 0);

    fs::write(&live, b"original").unwrap();
    snapshots.create(&id, &sid, "Before growth", 1000, false).unwrap();
    fs::write(&live, b"a larger disk").unwrap();
    snapshots.restore(&id, &sid, false, None).unwrap();
    assert_eq!(fs::read(&live).unwrap(), b"original");
}
