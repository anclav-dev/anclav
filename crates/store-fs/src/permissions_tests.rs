use std::os::unix::fs::PermissionsExt;
use std::sync::mpsc;
use std::time::Duration;

use anclav_app::ProfileStore;
use anclav_domain::{CustomToolKind, Grant, ProfileId, plugin_subject, profile_subject, tool_capability};

use super::*;
use crate::profiles::FsProfiles;

#[test]
fn missing_file_returns_default_and_noop_updates_write_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsPermissions::new(Layout::new(dir.path()));

    assert_eq!(store.load().unwrap(), PermissionsState::default());
    assert_eq!(
        store
            .get_permission(&profile_subject("work"), &tool_capability("rust/cargo"))
            .unwrap(),
        Permission::default()
    );
    assert!(store.custom_tools(&profile_subject("work")).unwrap().is_empty());

    store.forget_subject(&profile_subject("work")).unwrap();
    assert!(
        !store
            .remove_custom_tool(&profile_subject("work"), "custom/x")
            .unwrap()
    );
    assert!(
        !store.path().exists(),
        "no-op writes must not create permissions.json"
    );
}

#[test]
fn permissions_persist_atomically_with_0600_mode_for_profiles_and_plugins() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsPermissions::new(Layout::new(dir.path()));
    let work = profile_subject("work");
    let other = profile_subject("other");
    let plugin = plugin_subject("acme.lint");
    let xcode = tool_capability("apple/xcodebuild");
    let cargo = tool_capability("rust/cargo");

    store
        .set_permission(
            &work,
            &xcode,
            Permission {
                enabled: true,
                grant: Grant::Always,
            },
        )
        .unwrap();
    store
        .set_permission(
            &other,
            &cargo,
            Permission {
                enabled: true,
                grant: Grant::Session,
            },
        )
        .unwrap();
    store
        .set_permission(
            &plugin,
            "fs:read",
            Permission {
                enabled: true,
                grant: Grant::Ask,
            },
        )
        .unwrap();

    let mode = fs::metadata(store.path()).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "permissions.json must be owner-only 0600");

    assert_eq!(
        store.get_permission(&work, &xcode).unwrap(),
        Permission {
            enabled: true,
            grant: Grant::Always,
        }
    );
    assert_eq!(
        store.get_permission(&other, &cargo).unwrap(),
        Permission {
            enabled: true,
            grant: Grant::Session,
        }
    );
    assert_eq!(
        store.get_permission(&plugin, "fs:read").unwrap(),
        Permission {
            enabled: true,
            grant: Grant::Ask,
        }
    );
}

#[test]
fn custom_tools_and_forget_subject_clean_up_without_affecting_siblings() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsPermissions::new(Layout::new(dir.path()));
    let work = profile_subject("work");
    let other = profile_subject("other");
    let plugin = plugin_subject("acme.lint");
    let xcode = tool_capability("apple/xcodebuild");
    let cargo = tool_capability("rust/cargo");
    let tool = CustomTool::new(CustomToolKind::Sdk, "vendor-sdk", "/opt/sdks/vendor").unwrap();

    store
        .set_permission(
            &work,
            &xcode,
            Permission {
                enabled: true,
                grant: Grant::Always,
            },
        )
        .unwrap();
    store
        .set_permission(
            &other,
            &cargo,
            Permission {
                enabled: true,
                grant: Grant::Session,
            },
        )
        .unwrap();
    store
        .set_permission(
            &plugin,
            "fs:read",
            Permission {
                enabled: true,
                grant: Grant::Ask,
            },
        )
        .unwrap();
    store.add_custom_tool(&work, tool.clone()).unwrap();
    store
        .set_permission(
            &work,
            &tool_capability(&tool.id),
            Permission {
                enabled: true,
                grant: Grant::Always,
            },
        )
        .unwrap();

    // Invalid custom tool is rejected without corrupting persisted state.
    let bad = CustomTool {
        id: "custom/bad".into(),
        kind: CustomToolKind::Program,
        name: "bad/name".into(),
        path: "/opt/bin/bad".into(),
    };
    assert!(store.add_custom_tool(&work, bad).is_err());
    assert_eq!(store.custom_tools(&work).unwrap(), vec![tool.clone()]);

    // Removing custom tool clears both the custom entry and its grant.
    assert!(store.remove_custom_tool(&work, &tool.id).unwrap());
    assert!(store.custom_tools(&work).unwrap().is_empty());
    assert_eq!(
        store.get_permission(&work, &tool_capability(&tool.id)).unwrap(),
        Permission::default()
    );

    // Forgetting a deleted profile removes all its entries while preserving siblings.
    store.add_custom_tool(&work, tool).unwrap();
    store.forget_subject(&work).unwrap();
    assert_eq!(
        store.get_permission(&work, &xcode).unwrap(),
        Permission::default()
    );
    assert!(store.custom_tools(&work).unwrap().is_empty());
    assert_eq!(
        store.get_permission(&other, &cargo).unwrap(),
        Permission {
            enabled: true,
            grant: Grant::Session,
        }
    );
    assert_eq!(
        store.get_permission(&plugin, "fs:read").unwrap(),
        Permission {
            enabled: true,
            grant: Grant::Ask,
        }
    );
}

#[test]
fn corrupt_json_fails_closed_on_load_and_update() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsPermissions::new(Layout::new(dir.path()));
    fs::write(store.path(), "{not valid json").unwrap();

    assert!(store.load().is_err());
    assert!(
        store
            .set_permission(
                &profile_subject("work"),
                &tool_capability("rust/cargo"),
                Permission {
                    enabled: true,
                    grant: Grant::Ask,
                },
            )
            .is_err()
    );
    assert_eq!(
        fs::read_to_string(store.path()).unwrap(),
        "{not valid json",
        "corrupt file must not be overwritten"
    );
}

#[test]
fn symlinks_are_refused_for_both_data_and_lock_files() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsPermissions::new(Layout::new(dir.path()));
    let target = dir.path().join("outside.json");
    fs::write(&target, b"{}").unwrap();
    std::os::unix::fs::symlink(&target, store.path()).unwrap();

    let err = store.load().unwrap_err();
    assert!(err.to_string().contains("symlink"), "{err}");
    let err = store
        .set_permission(
            &profile_subject("work"),
            &tool_capability("rust/cargo"),
            Permission {
                enabled: true,
                grant: Grant::Always,
            },
        )
        .unwrap_err();
    assert!(err.to_string().contains("symlink"), "{err}");

    // Dangling symlink must also fail closed rather than look missing.
    fs::remove_file(store.path()).unwrap();
    std::os::unix::fs::symlink(dir.path().join("does-not-exist"), store.path()).unwrap();
    let err = store.load().unwrap_err();
    assert!(err.to_string().contains("symlink"), "{err}");

    // Symlinked lock file is refused too.
    fs::remove_file(store.path()).unwrap();
    let _ = fs::remove_file(store.lock_path());
    let lock_target = dir.path().join("outside.lock");
    fs::write(&lock_target, b"").unwrap();
    std::os::unix::fs::symlink(&lock_target, store.lock_path()).unwrap();
    let err = store.lock().unwrap_err();
    assert!(err.to_string().contains("symlink"), "{err}");
}

#[test]
fn lock_serializes_concurrent_writers_and_preserves_every_update() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsPermissions::new(Layout::new(dir.path()));
    let guard = store.lock().unwrap();
    assert!(store.lock_path().is_file());

    let other = store.clone();
    let (tx, rx) = mpsc::channel();
    let handle = std::thread::spawn(move || {
        let _held = other.lock().unwrap();
        let _ = tx.send(());
    });

    assert!(
        rx.recv_timeout(Duration::from_millis(80)).is_err(),
        "second thread must wait while permissions.lock is held"
    );
    drop(guard);
    rx.recv_timeout(Duration::from_secs(2))
        .expect("second thread acquires permissions.lock once dropped");
    handle.join().unwrap();

    // Concurrent writers adding distinct capabilities keep every entry.
    std::thread::scope(|s| {
        for worker in 0..4 {
            let store = store.clone();
            s.spawn(move || {
                let subject = profile_subject("shared");
                for idx in 0..25 {
                    let cap = tool_capability(&format!("set/tool-{worker}-{idx}"));
                    store
                        .set_permission(
                            &subject,
                            &cap,
                            Permission {
                                enabled: true,
                                grant: Grant::Session,
                            },
                        )
                        .unwrap();
                }
            });
        }
    });
    let state = store.load().unwrap();
    assert_eq!(state.enabled(&profile_subject("shared")).len(), 100);
}

#[test]
fn lock_never_collides_with_a_profile_named_permissions() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let perms = FsPermissions::new(layout.clone());
    let profiles = FsProfiles::new(layout);
    let id = ProfileId::try_from("permissions").unwrap();

    let _perm_lock = perms.lock().unwrap();
    let _profile_lock = profiles.lock(&id).unwrap();
}
