//! A plain snapshot contains the guest disk, but the sync base stays on the host.

use anclav_domain::{ProfileId, Project, ProjectName, SnapshotId};

use super::{Env, ProfileStore};

fn project_snapshot(env: &Env, encrypted: bool) -> (ProfileId, SnapshotId) {
    let id = env.make_local_profile("Project", encrypted);
    let mut profile = env.store.load(&id).unwrap().unwrap();
    for name in ["app", "docs"] {
        profile.projects.push(
            Project::new(
                ProjectName::try_from(name.to_owned()).unwrap(),
                format!("/work/{name}").into(),
                Vec::new(),
                name.to_owned(),
            )
            .unwrap(),
        );
    }
    env.store.save(&profile).unwrap();
    env.snapshots.put_disk(&id, encrypted, b"before");
    let snap = env.service().create_at(&id, None, 1000).unwrap();
    env.snapshots.put_disk(&id, encrypted, b"after");
    (id, snap.id)
}

#[test]
fn each_plain_restore_invalidates_every_projects_previous_sync_base() {
    let env = Env::new();
    let (id, snap) = project_snapshot(&env, false);
    let mut before = env.store.load(&id).unwrap().unwrap();
    for _ in 0..2 {
        env.service().restore(&id, &snap).unwrap();
        let after = env.store.load(&id).unwrap().unwrap();
        for (old, new) in before.projects.iter_mut().zip(&after.projects) {
            assert_ne!(old.binding, new.binding);
            assert_eq!(Project::binding_id(&new.binding), old.name.as_str());
            assert_eq!(new.binding.matches(":restore:").count(), 1);
            old.binding.clone_from(&new.binding);
        }
        assert_eq!(before, after);
    }
}

#[test]
fn a_failed_profile_write_prevents_the_disk_swap() {
    let env = Env::new();
    let (id, snap) = project_snapshot(&env, false);
    *env.store.fail_save.borrow_mut() = true;
    assert!(env.service().restore(&id, &snap).is_err());
    assert_eq!(env.snapshots.disk_bytes(&id, false).unwrap(), b"after");
}

#[test]
fn encrypted_snapshot_restore_also_invalidates_project_sync_bases_and_rolls_back_on_swap_error() {
    let env = Env::new();
    let (id, snap) = project_snapshot(&env, true);
    let before = env.store.load(&id).unwrap().unwrap();
    env.service().restore(&id, &snap).unwrap();
    let after = env.store.load(&id).unwrap().unwrap();
    for (old, new) in before.projects.iter().zip(&after.projects) {
        assert_ne!(old.binding, new.binding);
        assert_eq!(Project::binding_id(&new.binding), old.name.as_str());
        assert_eq!(new.binding.matches(":restore:").count(), 1);
    }

    *env.snapshots.fail_restore.borrow_mut() = true;
    assert!(env.service().restore(&id, &snap).is_err());
    assert_eq!(env.store.load(&id).unwrap().unwrap(), after);
}

#[test]
fn a_failed_disk_swap_keeps_the_original_bindings() {
    let env = Env::new();
    let (id, snap) = project_snapshot(&env, false);
    let before = env.store.load(&id).unwrap();
    *env.snapshots.fail_restore.borrow_mut() = true;
    assert!(env.service().restore(&id, &snap).is_err());
    assert_eq!(env.store.load(&id).unwrap(), before);
}
