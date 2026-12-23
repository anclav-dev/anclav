use super::*;
use crate::error::ErrorKind;
use crate::profile_create::{CreateProfileRequest, create_profile_in_core, create_profile_with_wg};
use anclav_domain::{Device, ServerId, WireGuard};
use rand::SeedableRng;

fn device() -> Device {
    Device::generate(&mut rand::rngs::StdRng::seed_from_u64(3), "")
}

#[test]
fn a_change_touches_only_what_it_names() {
    let before = device();
    let change = DeviceChange {
        hostname: Some(" build-07 ".into()),
        cpu: Some("cortex-a76".into()),
        ..DeviceChange::default()
    };
    let after = apply(change, before.clone()).unwrap();
    assert_eq!(after.hostname.as_str(), "build-07");
    assert_eq!(after.cpu.known_model().unwrap().name, "Cortex-A76");
    assert_eq!((after.user, after.machine_id), (before.user, before.machine_id));
}

#[test]
fn bad_names_are_refused_as_invalid() {
    for change in [
        DeviceChange {
            hostname: Some("not a host".into()),
            ..DeviceChange::default()
        },
        DeviceChange {
            user: Some("Root!".into()),
            ..DeviceChange::default()
        },
        DeviceChange {
            timezone: Some("not a zone".into()),
            ..DeviceChange::default()
        },
    ] {
        assert_eq!(apply(change, device()).unwrap_err().kind, ErrorKind::Invalid);
    }
}

#[test]
fn an_own_cpu_identity_is_checked_as_the_command_line_checks_it() {
    let midr = |v: &str| DeviceChange {
        midr: Some(v.into()),
        ..DeviceChange::default()
    };
    let own = apply(midr("0x481fd010"), device()).unwrap();
    assert_eq!(own.cpu.midr(), 0x481f_d010);
    assert!(own.cpu.known_model().is_none(), "Kunpeng's name, N1's features");
    let expected_midr = if cfg!(target_arch = "x86_64") {
        None
    } else {
        Some("0x481fd010")
    };
    assert_eq!(views::device(&own).midr.as_deref(), expected_midr);
    let back = apply(midr(""), own).unwrap();
    assert!(back.cpu.known_model().is_some(), "empty: the model's own again");
    let apple = apply(midr("0x611f0490"), device()).unwrap_err();
    assert_eq!(
        (apple.code, apple.field),
        (Code::MidrApple, Some(crate::error::Field::Midr))
    );
    assert_eq!(apply(midr("zz"), device()).unwrap_err().code, Code::Midr);
}

fn test_core(dir: &std::path::Path) -> Core {
    let layout = anclav_store_fs::Layout::new(dir);
    let vault = anclav_store_fs::Vault::for_tests(&layout, anclav_store_fs::ProgramDirs::only(Vec::new()));
    Core::new(
        layout,
        vault,
        std::path::PathBuf::new(),
        std::path::PathBuf::new(),
    )
}

fn sample_approval(digest: &str) -> anclav_app::HostBuildApproval {
    anclav_app::HostBuildApproval {
        digest: digest.to_owned(),
        approved_at: 1_733_976_309,
        scripts: std::collections::BTreeMap::from([("build.rs".to_owned(), digest.to_owned())]),
    }
}

#[test]
fn delete_profile_revokes_stored_host_build_trust_entries() {
    let dir = tempfile::tempdir().unwrap();
    let core = test_core(dir.path());
    let mut rng = rand::rngs::StdRng::seed_from_u64(7);
    let doomed = core.profile_service().create("doomed", &mut rng).unwrap();
    let keeper = core.profile_service().create("keeper", &mut rng).unwrap();

    let digest_a = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let digest_b = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
    {
        let _lock = core.host_build_trust.lock().unwrap();
        core.host_build_trust
            .set(&doomed.id, "app", &sample_approval(digest_a))
            .unwrap();
        core.host_build_trust
            .set(&doomed.id, "tool", &sample_approval(digest_a))
            .unwrap();
        core.host_build_trust
            .set(&keeper.id, "app", &sample_approval(digest_b))
            .unwrap();
    }

    let (deleted_id, trust_result) = delete_profile_in_core(&core, doomed.id.as_str()).unwrap();
    assert_eq!(deleted_id, doomed.id);
    trust_result.unwrap();

    assert!(core.host_build_trust.get(&doomed.id, "app").unwrap().is_none());
    assert!(core.host_build_trust.get(&doomed.id, "tool").unwrap().is_none());
    assert_eq!(
        core.host_build_trust
            .get(&keeper.id, "app")
            .unwrap()
            .map(|a| a.digest),
        Some(digest_b.to_owned())
    );
}

#[test]
fn delete_profile_succeeds_cleanly_without_existing_trust_file() {
    let dir = tempfile::tempdir().unwrap();
    let core = test_core(dir.path());
    let mut rng = rand::rngs::StdRng::seed_from_u64(8);
    let profile = core.profile_service().create("fresh", &mut rng).unwrap();

    let (deleted_id, trust_result) = delete_profile_in_core(&core, profile.id.as_str()).unwrap();
    assert_eq!(deleted_id, profile.id);
    trust_result.unwrap();
    assert!(
        !dir.path().join(anclav_store_fs::HOST_BUILD_TRUST_FILE).exists(),
        "no-op revoke must not create host-build-trust.json"
    );
}

fn checked_server(name: &str, seed: u64, gocryptfs: bool) -> anclav_domain::Server {
    let mut server = anclav_domain::Server::new(
        ServerId::generate(&mut rand::rngs::StdRng::seed_from_u64(seed)),
        anclav_domain::ServerName::try_from(name).unwrap(),
        anclav_domain::ServerHost::try_from("srv.example").unwrap(),
        anclav_domain::SSH_PORT,
        anclav_domain::ServerUser::try_from("me").unwrap(),
        anclav_domain::ServerKey::Own(anclav_domain::KeyName::try_from("id_ed25519").unwrap()),
    );
    server.health = anclav_domain::ServerHealth::Checked {
        facts: anclav_domain::ServerFacts {
            os: "Linux".into(),
            machine: "x86_64".into(),
            kernel: "6.12.48".into(),
            kvm: anclav_domain::Kvm::Usable,
            free_bytes: Some(100 * 1024 * 1024 * 1024),
            used_bytes: None,
            total_bytes: None,
            systemd_user: true,
            gocryptfs,
            linger: true,
            swap: false,
            swap_wipe: false,
            part: None,
            boot_id: None,
        },
    };
    server
}

#[test]
fn create_profile_supports_local_encryption_on_macos_and_refuses_otherwise() {
    let dir = tempfile::tempdir().unwrap();
    let core = test_core(dir.path());
    let res = create_profile_in_core(
        &core,
        CreateProfileRequest {
            name: "LocalEnc".into(),
            device: device(),
            resources: core.profile_service().new_resources().into(),
            exit: "none".into(),
            server: None,
            runtime_mode: None,
            folder: None,
            encrypted: true,
            persona_enabled: false,
            agents_enabled: true,
            vault_enabled: false,
        },
    );
    if anclav_app::LocalCrypt::available(&*core.local_crypt).is_ok() {
        let created = res.unwrap();
        assert!(created.encrypted);
        assert_eq!(created.location, Location::Local);
        assert!(core.layout.vault_bundle(&created.id).is_dir());
        let vault_id = created.vault_id.as_ref().unwrap();
        let secrets = anclav_app::SecretVault::get(&core.vault, vault_id).unwrap();
        assert!(secrets.disk_key.is_some());
    } else {
        let err = res.unwrap_err();
        assert_eq!(err.code, Code::Encryption);
        assert_eq!(err.params["why"], "localUnsupported");
    }
}

#[test]
fn create_profile_rejects_encryption_on_server_without_gocryptfs() {
    let dir = tempfile::tempdir().unwrap();
    let core = test_core(dir.path());
    let server = checked_server("plain-box", 11, false);
    anclav_app::ServerStore::save(&core.servers, &server).unwrap();

    let err = create_profile_in_core(
        &core,
        CreateProfileRequest {
            name: "RemotePlain".into(),
            device: device(),
            resources: core.profile_service().new_resources().into(),
            exit: "none".into(),
            server: Some(server.id.to_string()),
            runtime_mode: None,
            folder: None,
            encrypted: true,
            persona_enabled: false,
            agents_enabled: true,
            vault_enabled: false,
        },
    )
    .unwrap_err();
    assert_eq!(err.code, Code::Encryption);
    assert_eq!(err.params["why"], "serverNoGocryptfs");
    assert_eq!(err.params["name"], "plain-box");
}

#[test]
fn create_profile_creates_encrypted_server_profile_in_folder_with_disk_key() {
    let dir = tempfile::tempdir().unwrap();
    let core = test_core(dir.path());
    let server = checked_server("crypt-box", 12, true);
    anclav_app::ServerStore::save(&core.servers, &server).unwrap();
    let mut rng = rand::rngs::StdRng::seed_from_u64(13);
    let folder = core.folders().create("Work", 1, &mut rng).unwrap();

    let created = create_profile_in_core(
        &core,
        CreateProfileRequest {
            name: "RemoteEnc".into(),
            device: device(),
            resources: core.profile_service().new_resources().into(),
            exit: "system".into(),
            server: Some(server.id.to_string()),
            runtime_mode: None,
            folder: Some(folder.id.to_string()),
            encrypted: true,
            persona_enabled: false,
            agents_enabled: true,
            vault_enabled: false,
        },
    )
    .unwrap();
    assert!(created.encrypted);
    assert_eq!(created.location, Location::Server(server.id));
    assert_eq!(created.folder, Some(folder.id));
    assert_eq!(created.exit, anclav_domain::PublicExit::System);
    let vault_id = created.vault_id.as_ref().unwrap();
    let secrets = anclav_app::SecretVault::get(&core.vault, vault_id).unwrap();
    assert!(secrets.disk_key.is_some());
}

#[test]
fn delete_profile_clears_server_autostart_wanted_entry() {
    let dir = tempfile::tempdir().unwrap();
    let core = test_core(dir.path());
    let server = checked_server("box", 15, false);
    anclav_app::ServerStore::save(&core.servers, &server).unwrap();

    let created = create_profile_in_core(
        &core,
        CreateProfileRequest {
            name: "LocalBox".into(),
            device: device(),
            resources: core.profile_service().new_resources().into(),
            exit: "none".into(),
            server: None,
            runtime_mode: None,
            folder: None,
            encrypted: false,
            persona_enabled: false,
            agents_enabled: true,
            vault_enabled: false,
        },
    )
    .unwrap();
    core.server_autostart
        .mark_running(&server.id, &created.id)
        .unwrap();
    core.server_autostart
        .record_boot_id(&server.id, "boot-1")
        .unwrap();

    let (_, trust_res) = delete_profile_in_core(&core, created.id.as_str()).unwrap();
    trust_res.unwrap();
    assert_eq!(
        core.server_autostart
            .record_boot_id(&server.id, "boot-2")
            .unwrap(),
        anclav_app::RebootCheck::Rebooted { wanted: Vec::new() }
    );
}

#[test]
fn create_profile_and_toggle_agents_enabled_persist_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    let core = test_core(dir.path());
    let created = create_profile_in_core(
        &core,
        CreateProfileRequest {
            name: "SafeBrowser".into(),
            device: device(),
            resources: core.profile_service().new_resources().into(),
            exit: "none".into(),
            server: None,
            runtime_mode: None,
            folder: None,
            encrypted: false,
            persona_enabled: true,
            agents_enabled: false,
            vault_enabled: true,
        },
    )
    .unwrap();
    assert!(!created.agents_enabled);
    assert!(created.persona_enabled);
    assert!(created.vault_enabled);

    let reenabled = core
        .profile_service()
        .set_agents_enabled(&created.id, true)
        .unwrap();
    assert!(reenabled.agents_enabled);
    assert!(core.profile_service().get(&created.id).unwrap().agents_enabled);
}

#[test]
fn create_profile_with_wg_rolls_back_profile_when_set_exit_fails() {
    let dir = tempfile::tempdir().unwrap();
    let core = test_core(dir.path());
    // Point the vault at 1Password with empty ProgramDirs so storing the
    // WireGuard key inside `set_exit` fails deterministically.
    core.settings
        .update(|s| s.secrets.kind = anclav_app::StoreKind::OnePassword)
        .unwrap();
    let wg = WireGuard::from_conf(
        "[Interface]\nPrivateKey = yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=\nAddress = 10.66.0.2/32\n\
         [Peer]\nPublicKey = xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=\nEndpoint = vpn.example.com:51820\nAllowedIPs = 0.0.0.0/0\n",
    )
    .unwrap();
    let err = create_profile_with_wg(
        &core,
        CreateProfileRequest {
            name: "OrphanCheck".into(),
            device: device(),
            resources: core.profile_service().new_resources().into(),
            exit: "none".into(),
            server: None,
            runtime_mode: None,
            folder: None,
            encrypted: false,
            persona_enabled: false,
            agents_enabled: true,
            vault_enabled: false,
        },
        Some(wg),
    )
    .unwrap_err();
    assert_ne!(err.kind, ErrorKind::Invalid);
    assert!(
        core.profile_service().list().unwrap().is_empty(),
        "failed WireGuard set_exit must roll back the newly created profile"
    );
}
