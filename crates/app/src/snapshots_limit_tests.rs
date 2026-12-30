use super::*;

#[test]
fn enforces_name_validation_and_per_profile_snapshot_cap() {
    let env = Env::new();
    let id = env.make_local_profile("CapTest", false);
    env.snapshots.put_disk(&id, false, b"bytes");

    assert!(matches!(
        env.service().create_at(&id, Some("   "), 1),
        Err(AppError::Snapshot(SnapshotError::EmptyName))
    ));
    assert!(matches!(
        env.service().create_at(&id, Some("bad\nname"), 1),
        Err(AppError::Snapshot(SnapshotError::ControlChars))
    ));
    assert!(matches!(
        env.service()
            .create_at(&id, Some(&"x".repeat(SNAPSHOT_NAME_MAX_LEN + 1)), 1),
        Err(AppError::Snapshot(SnapshotError::NameTooLong { .. }))
    ));

    for i in 0..SNAPSHOTS_MAX_PER_PROFILE {
        env.service()
            .create_at(&id, Some(&format!("Snap {i}")), 1_000 + i as u64)
            .unwrap();
    }
    let saved = env.service().list(&id).unwrap();
    env.snapshots.put_disk(&id, false, b"unsaved work");
    assert!(matches!(
        env.service().restore_with_options(&id, &saved[0].id, true),
        Err(AppError::Snapshot(SnapshotError::TooMany { .. }))
    ));
    assert_eq!(env.snapshots.disk_bytes(&id, false).unwrap(), b"unsaved work");
    assert_eq!(env.service().list(&id).unwrap(), saved);
    assert!(matches!(
        env.service().create_at(&id, Some("One too many"), 2_000),
        Err(AppError::Snapshot(SnapshotError::TooMany { max })) if max == SNAPSHOTS_MAX_PER_PROFILE
    ));
}
