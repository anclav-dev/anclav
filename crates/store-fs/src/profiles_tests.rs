use super::*;
use anclav_domain::{Component, Components, Device, FontSystem, PublicExit, Resources};
use rand::SeedableRng;
use rand::rngs::StdRng;

pub(crate) fn profile(id: &str) -> Profile {
    Profile {
        id: ProfileId::try_from(id).unwrap(),
        name: id.into(),
        device: Device::generate(&mut StdRng::seed_from_u64(1), ""),
        resources: Resources::default(),
        device_revision: 1,
        exit: PublicExit::System,
        entry: anclav_domain::EntryOverride::Inherit,
        exit_pin: anclav_domain::ExitPin::Off,
        projects: vec![],
        presets: Presets::default(),
        browser: None,
        components: Components::default(),
        vault_id: None,
        harnesses: std::collections::BTreeMap::new(),
        providers: std::collections::BTreeSet::new(),
        signs_in: std::collections::BTreeSet::new(),
        accounts: std::collections::BTreeMap::new(),
        forget_other_accounts: false,
        endpoints: Vec::new(),
        claude_code_endpoint: None,
        endpoint_keys: std::collections::BTreeSet::new(),
        variables: std::collections::BTreeSet::new(),
        location: anclav_domain::Location::Local,
        runtime_mode: anclav_domain::ServerMode::MicroVm,
        encrypted: false,
        journal: JournalSettings::default(),
        folder: None,
        icon: None,
        color: None,
        host_build_mode: HostBuildMode::Off,
        persona_enabled: false,
        agents_enabled: true,
        vault_enabled: false,
        pinned_ports: vec![],
        ephemeral: false,
        ephemeral_expires_at: None,
        notes: None,
        tags: vec![],
        keep_awake: false,
    }
}

#[test]
fn a_profile_is_created_once_under_its_id() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsProfiles::new(Layout::new(dir.path()));
    let first = profile("work");
    assert!(store.create(&first).unwrap());
    let mut second = profile("work");
    second.name = "Another".into();
    assert!(!store.create(&second).unwrap(), "the id is taken");
    assert_eq!(store.load(&first.id).unwrap(), Some(first));
}

#[test]
fn profiles_and_state_survive_a_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsProfiles::new(Layout::new(dir.path()));
    let p = profile("work");
    store.save(&p).unwrap();
    assert_eq!(store.load(&p.id).unwrap(), Some(p.clone()));
    assert_eq!(store.list().unwrap(), vec![p.clone()]);
    assert_eq!(store.state(&p.id).unwrap(), MachineState::default());
    let st = MachineState {
        applied_revision: Some(1),
        image: Some("x".into()),
        presets: Some(Presets::default()),
        browser: Some(BrowserPersona::new((1440, 900), 7).unwrap()),
        resources: Some(anclav_domain::Resources::default()),
        components: Some(Components::default()),
        forget_browser_data: true,
        fonts: Some(FontSystem::MacOs),
        browser_override: Some("a".repeat(64)),
        host_build_mode: Some(HostBuildMode::Full),
        persona_enabled: Some(true),
        agents_enabled: Some(false),
        journal: Some(JournalSettings { on: true, keep: true }),
        harness_permissions: Some(HarnessPermissions::default()),
    };
    store.set_state(&p.id, &st).unwrap();
    assert_eq!(store.state(&p.id).unwrap(), st);
    // Legacy state.json with `host_build_enabled: true` migrates to `Some(Restricted)`.
    let state_path = dir.path().join("profiles/work/state.json");
    fs::write(&state_path, r#"{"host_build_enabled":true}"#).unwrap();
    assert_eq!(
        store.state(&p.id).unwrap().host_build_mode,
        Some(HostBuildMode::Restricted)
    );
    fs::write(&state_path, r#"{"host_build_enabled":false}"#).unwrap();
    assert_eq!(
        store.state(&p.id).unwrap().host_build_mode,
        Some(HostBuildMode::Off)
    );
    fs::write(dir.path().join("profiles/.DS_Store"), b"x").unwrap();
    fs::create_dir_all(dir.path().join("profiles/broken")).unwrap();
    fs::write(dir.path().join("profiles/broken/profile.json"), b"{").unwrap();
    assert_eq!(store.list().unwrap(), vec![p.clone()], "strays are skipped");
    store.delete(&p.id).unwrap();
    assert_eq!(store.load(&p.id).unwrap(), None);
    assert!(store.list().unwrap().is_empty());
}

#[test]
fn changes_from_many_threads_wait_for_each_other_and_none_is_lost() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsProfiles::new(Layout::new(dir.path()));
    let p = profile("work");
    store.save(&p).unwrap();
    let writers = 8;
    std::thread::scope(|s| {
        for _ in 0..writers {
            s.spawn(|| {
                // Each thread its own store, as two processes would have.
                let store = FsProfiles::new(Layout::new(dir.path()));
                let _lock = store.lock(&p.id).unwrap();
                let mut now = store.load(&p.id).unwrap().unwrap();
                std::thread::sleep(std::time::Duration::from_millis(5));
                now.device_revision += 1;
                store.save(&now).unwrap();
            });
        }
    });
    assert_eq!(store.load(&p.id).unwrap().unwrap().device_revision, 1 + writers);
    let missing = ProfileId::try_from("gone").unwrap();
    drop(store.lock(&missing).unwrap());
    assert!(
        !dir.path().join("profiles/gone").exists(),
        "no folder for a profile that does not exist"
    );
    assert!(store.unreadable().unwrap().is_empty());
    let left = fs::read_dir(dir.path().join("locks")).unwrap().count();
    assert_eq!(left, 0, "a lock file stays only while it is held");
}

#[test]
fn a_deleted_profiles_id_is_never_made_again() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsProfiles::new(Layout::new(dir.path()));
    let old = profile("work");
    assert!(store.create(&old).unwrap());
    store.delete(&old.id).unwrap();
    assert!(
        !store.create(&profile("work")).unwrap(),
        "a new «Work» takes the next id, never the deleted one's"
    );
    assert!(!dir.path().join("profiles/work").exists());
    assert!(store.create(&profile("work-2")).unwrap());
    // A rollback of a creation retires its id as well: it may have left traces.
    store.delete(&ProfileId::try_from("never-made").unwrap()).unwrap();
    assert!(!store.create(&profile("never-made")).unwrap());
}

#[test]
fn a_profile_deleted_under_its_lock_keeps_the_others_waiting() {
    const LOCK_SETTLE: std::time::Duration = std::time::Duration::from_millis(10);
    let dir = tempfile::tempdir().unwrap();
    let store = FsProfiles::new(Layout::new(dir.path()));
    let p = profile("work");
    store.save(&p).unwrap();
    let held = store.lock(&p.id).unwrap();
    let (got, wait) = std::sync::mpsc::channel();
    let (blocked_ready_tx, blocked_ready_rx) = std::sync::mpsc::channel();
    let (late_ready_tx, late_ready_rx) = std::sync::mpsc::channel();
    std::thread::scope(|s| {
        // A change that comes while the delete runs: it waits for the delete,
        // then finds no profile (and makes no folder for it).
        let blocked = s.spawn(|| {
            let other = FsProfiles::new(Layout::new(dir.path()));
            blocked_ready_tx.send(()).unwrap();
            let _lock = other.lock(&p.id).unwrap();
            got.send(()).unwrap();
            other.load(&p.id).unwrap()
        });
        blocked_ready_rx.recv().unwrap();
        std::thread::yield_now();
        assert_eq!(
            wait.recv_timeout(LOCK_SETTLE),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout),
            "blocked waiter must not acquire the lock before delete"
        );
        store.delete(&p.id).unwrap();
        // One that only comes once the folder is gone waits as well.
        let late = s.spawn(|| {
            let other = FsProfiles::new(Layout::new(dir.path()));
            late_ready_tx.send(()).unwrap();
            let _lock = other.lock(&p.id).unwrap();
            got.send(()).unwrap();
            other.load(&p.id).unwrap()
        });
        late_ready_rx.recv().unwrap();
        std::thread::yield_now();
        assert_eq!(
            wait.recv_timeout(LOCK_SETTLE),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout),
            "nobody got the lock while it was held"
        );
        drop(held);
        assert_eq!(blocked.join().unwrap(), None);
        assert_eq!(late.join().unwrap(), None);
        assert!(wait.try_recv().is_ok());
        assert!(wait.try_recv().is_ok());
    });
    assert!(
        !dir.path().join("profiles/work").exists(),
        "nothing brought the folder back"
    );
}

#[test]
fn profiles_of_every_earlier_format_still_load() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsProfiles::new(Layout::new(dir.path()));
    let now = serde_json::to_value(profile("now")).unwrap();
    let without = |keys: &[&str]| {
        let mut v = now.clone();
        for k in keys {
            v.as_object_mut().unwrap().remove(*k);
        }
        v
    };
    let mut proxy_inline = without(&["vault_id", "projects"]);
    proxy_inline["exit"] = serde_json::json!({
        "kind": "socks5", "host": "127.0.0.1", "port": 1080, "user": "u", "password": "pw"
    });
    let formats = [
        ("before-exits", without(&["exit", "projects", "vault_id"])),
        ("before-projects", without(&["projects", "vault_id"])),
        ("before-vault-ids", without(&["vault_id"])),
        ("secrets-inline", proxy_inline),
    ];
    for (id, v) in &formats {
        let path = dir.path().join("profiles").join(id).join(PROFILE_FILE);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut v = v.clone();
        v["id"] = serde_json::Value::String((*id).into());
        fs::write(&path, serde_json::to_vec(&v).unwrap()).unwrap();
        let p = store.load(&ProfileId::try_from(*id).unwrap()).unwrap().unwrap();
        assert!(p.projects.is_empty() && p.vault_id.is_none(), "{id}");
    }
    assert_eq!(store.list().unwrap().len(), formats.len());
    assert!(store.unreadable().unwrap().is_empty());
}

#[test]
fn a_profile_that_cannot_be_read_is_reported_without_its_content() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsProfiles::new(Layout::new(dir.path()));
    let newer = dir.path().join("profiles/newer");
    fs::create_dir_all(&newer).unwrap();
    fs::write(
        newer.join(PROFILE_FILE),
        r#"{"id": "newer", "name": 42, "secret": "s3cret"}"#,
    )
    .unwrap();
    fs::create_dir_all(dir.path().join("profiles/empty")).unwrap();
    let u = store.unreadable().unwrap();
    let folders: Vec<&str> = u.iter().map(|u| u.folder.as_str()).collect();
    assert_eq!(folders, ["empty", "newer"]);
    assert!(
        u[1].reason.contains("another version") && !u[1].reason.contains("s3cret"),
        "{:?}",
        u[1]
    );
    assert!(store.list().unwrap().is_empty());
}

#[test]
fn a_profile_from_before_components_keeps_its_browser_and_a_new_one_has_none() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsProfiles::new(Layout::new(dir.path()));
    let p = profile("work");
    store.save(&p).unwrap();
    let file = dir.path().join("profiles/work/profile.json");
    let text = fs::read_to_string(&file).unwrap();
    let mut old: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        old["components"],
        serde_json::json!([]),
        "an empty set is written"
    );
    assert!(!store.load(&p.id).unwrap().unwrap().has_browser());
    old.as_object_mut().unwrap().remove("components");
    fs::write(&file, serde_json::to_string(&old).unwrap()).unwrap();
    let read = store.load(&p.id).unwrap().unwrap();
    assert!(read.has_browser(), "stored before components: the browser stays");
    assert!(read.components.has(Component::Browser));
}

#[test]
fn a_machine_start_waits_for_the_one_in_flight_but_not_for_profile_edits() {
    const SETTLE: std::time::Duration = std::time::Duration::from_millis(20);
    let dir = tempfile::tempdir().unwrap();
    let store = FsProfiles::new(Layout::new(dir.path()));
    let p = profile("work");
    store.save(&p).unwrap();
    let booting = store.machine_lock(&p.id).unwrap();
    // A profile edit goes on while a boot holds the machine's lock.
    drop(store.lock(&p.id).unwrap());
    let (got, wait) = std::sync::mpsc::channel();
    std::thread::scope(|s| {
        s.spawn(|| {
            let other = FsProfiles::new(Layout::new(dir.path()));
            let _second = other.machine_lock(&p.id).unwrap();
            got.send(()).unwrap();
        });
        assert_eq!(
            wait.recv_timeout(SETTLE),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout),
            "a second start waits for the boot in flight"
        );
        drop(booting);
        wait.recv().unwrap();
    });
    let left = fs::read_dir(dir.path().join("locks")).unwrap().count();
    assert_eq!(left, 0, "a lock file stays only while it is held");
}

#[test]
fn a_held_lease_is_never_taken_from_another_process_and_goes_with_its_holder() {
    let dir = tempfile::tempdir().unwrap();
    let session = FsProfiles::new(Layout::new(dir.path()));
    let pruner = FsProfiles::new(Layout::new(dir.path()));
    let id = ProfileId::try_from("disp-0a1b2c3d").unwrap();
    let lease = session.try_lease(&id).unwrap().expect("free at first");
    assert!(pruner.try_lease(&id).unwrap().is_none(), "held by the session");
    assert!(
        pruner.try_lease(&id).unwrap().is_none(),
        "still held, and not removed by a try"
    );
    drop(lease);
    let again = pruner.try_lease(&id).unwrap();
    assert!(again.is_some(), "a session that ended let it go");
    drop(again);
    let left = fs::read_dir(dir.path().join("locks")).unwrap().count();
    assert_eq!(left, 0, "a lock file stays only while it is held");
}

#[test]
fn try_lock_never_waits_for_a_held_lock() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsProfiles::new(Layout::new(dir.path()));
    let p = profile("work");
    store.save(&p).unwrap();
    let held = store.lock(&p.id).unwrap();
    assert!(
        store.try_lock(&p.id).unwrap().is_none(),
        "held elsewhere: not taken"
    );
    drop(held);
    let taken = store.try_lock(&p.id).unwrap();
    assert!(taken.is_some(), "free: taken");
    assert!(store.try_lock(&p.id).unwrap().is_none());
    drop(taken);
    let left = fs::read_dir(dir.path().join("locks")).unwrap().count();
    assert_eq!(left, 0, "a lock file stays only while it is held");
}
