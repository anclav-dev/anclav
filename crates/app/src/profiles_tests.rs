use super::*;
use crate::fakes::{FakeHost, FakeStore, FakeVault};
use anclav_domain::{Location, Presets, ProfileNameError, Resources};
use rand::SeedableRng;
use rand::rngs::StdRng;

#[test]
fn create_refuses_a_taken_name_and_an_empty_one() {
    let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
    let svc = ProfileService::new(&store, &host, &vault);
    let mut rng = StdRng::seed_from_u64(1);
    svc.create("Work", &mut rng).unwrap();
    assert!(matches!(svc.create(" work ", &mut rng), Err(AppError::Exists(n)) if n == "work"));
    assert!(matches!(
        svc.create("  ", &mut rng),
        Err(AppError::Name(ProfileNameError::Empty))
    ));
}

#[test]
fn any_name_is_kept_and_its_id_is_plain_and_unique() {
    let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
    let svc = ProfileService::new(&store, &host, &vault);
    let mut rng = StdRng::seed_from_u64(1);
    let client = svc.create("Клиент", &mut rng).unwrap();
    assert_eq!((client.name.as_str(), client.id.as_str()), ("Клиент", "klient"));
    // Another name that spells the same: the next free id.
    let other = svc.create("Klient", &mut rng).unwrap();
    assert_eq!(other.id.as_str(), "klient-2");
    let rocket = svc.create("🚀 ", &mut rng).unwrap();
    assert_eq!((rocket.name.as_str(), rocket.id.as_str()), ("🚀", "rocket"));
    let dots = svc.create("../", &mut rng).unwrap();
    assert!(dots.id.as_str().starts_with("profile-"), "{}", dots.id);
}

#[test]
fn a_profile_made_meanwhile_under_the_same_id_is_never_written_over() {
    let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
    let svc = ProfileService::new(&store, &host, &vault);
    let mut rng = StdRng::seed_from_u64(1);
    // Another window or the command line made «work» after this one listed.
    let elsewhere = FakeStore::default();
    let mut other = ProfileService::new(&elsewhere, &host, &vault)
        .create("Work (other window)", &mut rng)
        .unwrap();
    other.id = ProfileId::try_from("work").unwrap();
    *store.saved_meanwhile.borrow_mut() = Some(other.clone());
    let mine = svc.create("Work", &mut rng).unwrap();
    assert_eq!(mine.id.as_str(), "work-2");
    assert_eq!(store.load(&other.id).unwrap(), Some(other), "left as it was");
    assert_eq!(store.load(&mine.id).unwrap(), Some(mine));
}

#[test]
fn changing_the_device_bumps_the_revision_once() {
    let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
    let svc = ProfileService::new(&store, &host, &vault);
    let p = svc.create("Work", &mut StdRng::seed_from_u64(2)).unwrap();
    let mut d = p.device.clone();
    d.timezone = anclav_domain::Timezone::try_from("Europe/Berlin").unwrap();
    assert_eq!(
        svc.update_device(&p.id, d.clone(), &FakeHost)
            .unwrap()
            .profile
            .device_revision,
        2
    );
    assert_eq!(
        svc.update_device(&p.id, d, &FakeHost)
            .unwrap()
            .profile
            .device_revision,
        2
    );
}

#[test]
fn a_host_name_or_user_of_this_host_comes_back_with_the_saved_device() {
    let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
    let svc = ProfileService::new(&store, &host, &vault);
    let p = svc.create("Work", &mut StdRng::seed_from_u64(2)).unwrap();
    let mut d = p.device.clone();
    // The person's login name typed as the profile's user.
    d.user = anclav_domain::UserName::try_from("alice").unwrap();
    let saved = svc.update_device(&p.id, d.clone(), &FakeHost).unwrap();
    assert_eq!(saved.profile.device.user.as_str(), "alice");
    assert_eq!(
        saved.names_host,
        [Finding::HostValue {
            what: crate::HostValue::User,
            value: "alice".into()
        }]
    );
    // Told when it is saved, not again with every other change.
    d.timezone = anclav_domain::Timezone::try_from("Europe/Berlin").unwrap();
    assert!(
        svc.update_device(&p.id, d, &FakeHost)
            .unwrap()
            .names_host
            .is_empty()
    );
}

#[test]
fn a_made_disk_only_grows_and_only_the_disk_needs_the_guest() {
    let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
    let svc = ProfileService::new(&store, &host, &vault);
    let p = svc.create("Work", &mut StdRng::seed_from_u64(4)).unwrap();
    let mut r = p.resources;
    r.disk_mib = 32 * 1024;
    let grown = svc.update_resources(&p.id, r).expect("no disk yet: any size");
    assert_eq!(
        grown.device_revision,
        p.device_revision + 1,
        "the guest grows its disk"
    );
    r.cores = 2;
    r.memory_mib = 2048;
    let sized = svc.update_resources(&p.id, r).unwrap();
    assert_eq!(
        sized.device_revision, grown.device_revision,
        "cores and memory need no provisioning"
    );
    let state = crate::ports::MachineState {
        image: Some("test".into()),
        ..crate::ports::MachineState::default()
    };
    store.set_state(&p.id, &state).unwrap();
    r.disk_mib = 16 * 1024;
    assert!(matches!(
        svc.update_resources(&p.id, r),
        Err(AppError::DiskShrink {
            have: 32768,
            want: 16384
        })
    ));
    r.disk_mib = 128 * 1024;
    assert_eq!(
        svc.update_resources(&p.id, r).unwrap().resources.disk_mib,
        128 * 1024
    );
    // To the MiB: an odd size grows it, and one MiB less is a shrink.
    r.disk_mib = 128 * 1024 + 1;
    assert_eq!(
        svc.update_resources(&p.id, r).unwrap().resources.disk_mib,
        128 * 1024 + 1
    );
    r.disk_mib = 128 * 1024;
    assert!(matches!(
        svc.update_resources(&p.id, r),
        Err(AppError::DiskShrink { .. })
    ));
    r.disk_mib = 128 * 1024 + 1;
    r.cores = 200;
    assert!(matches!(
        svc.update_resources(&p.id, r),
        Err(AppError::Resources(_))
    ));
}

#[test]
fn new_cores_or_memory_wait_for_a_restart_without_provisioning() {
    let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
    let svc = ProfileService::new(&store, &host, &vault);
    let p = svc.create("Work", &mut StdRng::seed_from_u64(6)).unwrap();
    let booted = crate::ports::MachineState {
        resources: Some(p.resources),
        persona_enabled: Some(p.persona_enabled),
        ..crate::ports::MachineState::default()
    };
    let running = RuntimeStatus::Running {
        phase: crate::ports::MachinePhase::Ready,
        applied_revision: Some(p.device_revision),
        error: None,
        exit: Some(p.exit.clone()),
        identity: None,
        network: None,
        projects: vec![],
        browser: None,
        install: None,
        outdated: false,
        memory_given_back: 0,
        reach: crate::MachineReach::Local,
        ports: vec![],
        idle: None,
        tool_asks_seq: 0,
        tool_runs_seq: 0,
    };
    assert!(!crate::SinceBoot::of(&p, &running, &booted).any());
    let more = Resources {
        memory_mib: 8192,
        ..p.resources
    };
    let changed = crate::SinceBoot::of(&svc.update_resources(&p.id, more).unwrap(), &running, &booted);
    assert!(changed.resources && !changed.device);
}

#[test]
fn new_profiles_take_the_usual_sizes_within_the_host_and_a_drawn_device_is_kept() {
    let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
    let svc = ProfileService::new(&store, &host, &vault);
    let drawn = svc.draw(&mut StdRng::seed_from_u64(5));
    assert_eq!(
        drawn.cpu,
        anclav_domain::CpuChoice::Model(anclav_domain::CpuModelId::NeoverseN1)
    );
    assert_eq!(svc.new_resources(), Resources::recommended(host.limits()));
    assert!(svc.resource_warnings(&svc.new_resources()).is_empty());
    let p = svc
        .create_with("Work", drawn.clone(), svc.new_resources(), Location::Local)
        .unwrap();
    assert_eq!(
        (p.device, p.resources, p.exit),
        (drawn, svc.new_resources(), PublicExit::None)
    );
}

#[test]
fn changing_the_exit_keeps_the_device_revision() {
    let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
    let svc = ProfileService::new(&store, &host, &vault);
    let p = svc.create("Work", &mut StdRng::seed_from_u64(3)).unwrap();
    assert_eq!(p.exit, PublicExit::None, "new profiles have no exit yet");
    let exit: Exit = "socks5://127.0.0.1:1080".parse().unwrap();
    let changed = svc.set_exit(&p.id, &exit).unwrap();
    assert_eq!((changed.exit, changed.device_revision), (exit.public(), 1));
}

#[test]
fn an_exits_secrets_live_in_the_vault_not_in_the_profile() {
    let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
    let svc = ProfileService::new(&store, &host, &vault);
    let p = svc.create("Work", &mut StdRng::seed_from_u64(4)).unwrap();
    let exit: Exit = "http://bob:s3cret@proxy.example:3128".parse().unwrap();
    let p = svc.set_exit(&p.id, &exit).unwrap();
    assert!(
        !format!("{p:?}").contains("s3cret"),
        "the profile holds no password"
    );
    assert_eq!(svc.exit(&p).unwrap(), exit, "joined again for the machine");
    svc.delete(
        &p.id,
        &crate::fakes::FakeRuntime::default(),
        &crate::fakes::FakeDisks::default(),
        &crate::fakes::FakeKeys,
        false,
    )
    .unwrap();
    assert!(vault.keys().unwrap().is_empty(), "removed with the profile");
}

#[test]
fn secrets_are_kept_by_vault_id_and_orphans_are_forgotten() {
    let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
    let svc = ProfileService::new(&store, &host, &vault);
    let mut rng = StdRng::seed_from_u64(9);
    let a = svc.create("A", &mut rng).unwrap();
    let b = svc.create("B", &mut rng).unwrap();
    assert_ne!(a.vault_id, b.vault_id, "each profile its own item");
    let exit: Exit = "http://u:pw@proxy.example:3128".parse().unwrap();
    svc.set_exit(&a.id, &exit).unwrap();
    let orphan = VaultId::generate(&mut rng);
    let orphaned = ProfileSecrets {
        exit: exit.split().1,
        ..Default::default()
    };
    SecretVault::set(&vault, &orphan, &orphaned).unwrap();
    assert_eq!(
        svc.orphan_secrets(false).unwrap(),
        std::slice::from_ref(&orphan),
        "listed only"
    );
    assert_eq!(vault.keys().unwrap().len(), 2);
    // A profile folder that cannot be read: nothing is removed.
    store.broken.borrow_mut().push(crate::ports::UnreadableProfile {
        folder: "newer".into(),
        reason: "unknown field".into(),
    });
    assert!(svc.orphan_secrets(true).is_err());
    store.broken.borrow_mut().clear();
    assert_eq!(svc.orphan_secrets(true).unwrap().len(), 1);
    assert_eq!(vault.keys().unwrap(), [a.vault_id.clone().unwrap()]);
    assert_eq!(svc.exit(&svc.get(&a.id).unwrap()).unwrap(), exit);

    // A profile from before vault ids gets one when its exit is set.
    let mut old = svc.get(&b.id).unwrap();
    old.vault_id = None;
    store.save(&old).unwrap();
    let p = svc.set_exit(&b.id, &exit).unwrap();
    assert!(p.vault_id.is_some() && svc.get(&b.id).unwrap().vault_id == p.vault_id);
}

#[test]
fn presets_are_saved_and_kept_with_the_profile() {
    let (store, vault) = (FakeStore::default(), FakeVault::default());
    let svc = ProfileService::new(&store, &FakeHost, &vault);
    let p = svc.create("Work", &mut StdRng::seed_from_u64(1)).unwrap();
    assert_eq!(p.presets, Presets::default());
    let off = PresetChange::Set {
        preset: anclav_domain::Harness::Codex,
        on: false,
    };
    let saved = svc.change_presets(&p.id, &[off]).unwrap();
    assert_eq!(saved.device_revision, p.device_revision, "no provisioning");
    assert!(
        !svc.get(&p.id)
            .unwrap()
            .presets
            .is_on(anclav_domain::Harness::Codex)
    );
    // A list with a bad change changes nothing.
    let block = |h: &str| PresetChange::Block {
        host: h.parse().unwrap(),
    };
    assert!(
        svc.change_presets(&p.id, &[block("x.example"), block("co.uk")])
            .is_err()
    );
    assert_eq!(svc.get(&p.id).unwrap().presets.custom().count(), 0);
}

#[test]
fn exit_pin_is_validated_normalized_and_persisted() {
    let (store, vault) = (FakeStore::default(), FakeVault::default());
    let svc = ProfileService::new(&store, &FakeHost, &vault);
    let p = svc.create("Pinned", &mut StdRng::seed_from_u64(9)).unwrap();
    assert_eq!(p.exit_pin, ExitPin::Off);

    let saved = svc
        .set_exit_pin(
            &p.id,
            ExitPin::Country {
                expected: Some(" nl ".into()),
            },
        )
        .unwrap();
    assert_eq!(
        saved.exit_pin,
        ExitPin::Country {
            expected: Some("NL".into()),
        }
    );
    assert_eq!(svc.get(&p.id).unwrap().exit_pin, saved.exit_pin);

    assert!(
        svc.set_exit_pin(
            &p.id,
            ExitPin::Ip {
                expected: Some("not-an-ip".into()),
            },
        )
        .is_err()
    );
    // Failed validation leaves the saved pin unchanged.
    assert_eq!(svc.get(&p.id).unwrap().exit_pin, saved.exit_pin);
}

#[test]
fn a_renamed_profile_keeps_its_id_and_no_two_share_a_name() {
    let (store, vault) = (FakeStore::default(), FakeVault::default());
    let svc = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(1);
    let work = svc.create("Work", &mut rng).unwrap();
    svc.create("Home", &mut rng).unwrap();
    let renamed = svc.rename(&work.id, " Клиент ").unwrap();
    assert_eq!((renamed.name.as_str(), &renamed.id), ("Клиент", &work.id));
    assert_eq!(store.load(&work.id).unwrap().unwrap().name, "Клиент");
    assert!(matches!(svc.rename(&work.id, "home"), Err(AppError::Exists(_))));
    assert!(
        svc.rename(&work.id, "клиент").is_ok(),
        "its own name in another case"
    );
    assert!(matches!(
        svc.rename(&work.id, " "),
        Err(AppError::Name(ProfileNameError::Empty))
    ));
}

#[test]
fn all_of_the_hosts_memory_is_accepted_and_warned_about() {
    let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
    let svc = ProfileService::new(&store, &host, &vault);
    let p = svc.create("Work", &mut StdRng::seed_from_u64(5)).unwrap();
    let mut r = p.resources;
    assert!(svc.resource_warnings(&r).is_empty());
    let sizes = host.limits().sizes();
    r.memory_mib = sizes.max_memory_mib;
    r.cores = sizes.max_cores;
    let saved = svc
        .update_resources(&p.id, r)
        .expect("all the memory is a valid size");
    assert_eq!(saved.resources.memory_mib, 16384);
    assert_eq!(svc.resource_warnings(&r).len(), 2);
}
