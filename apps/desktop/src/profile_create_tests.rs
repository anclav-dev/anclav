use super::*;
use anclav_app::ServerStore;
use anclav_domain::{
    KeyName, Kvm, SSH_PORT, Server, ServerFacts, ServerHealth, ServerHost, ServerKey, ServerName, ServerUser,
};
use anclav_store_fs::{Layout, ProgramDirs, Vault};
use rand::SeedableRng;

fn test_core(dir: &std::path::Path) -> Core {
    let layout = Layout::new(dir);
    let vault = Vault::for_tests(&layout, ProgramDirs::only(Vec::new()));
    Core::new(
        layout,
        vault,
        std::path::PathBuf::new(),
        std::path::PathBuf::new(),
    )
}

fn checked_server(name: &str, user: &str, seed: u64, kvm: Kvm, gocryptfs: bool) -> Server {
    let mut s = Server::new(
        ServerId::generate(&mut rand::rngs::StdRng::seed_from_u64(seed)),
        ServerName::try_from(name).unwrap(),
        ServerHost::try_from("vps.example").unwrap(),
        SSH_PORT,
        ServerUser::try_from(user).unwrap(),
        ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
    );
    s.health = ServerHealth::Checked {
        facts: ServerFacts {
            os: "Linux".into(),
            machine: "x86_64".into(),
            kernel: "6.12.48".into(),
            kvm,
            free_bytes: Some(50 * 1024 * 1024 * 1024),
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
    s
}

fn req(
    core: &Core,
    name: &str,
    server: &Server,
    mode: Option<ServerMode>,
    encrypted: bool,
) -> CreateProfileRequest {
    CreateProfileRequest {
        name: name.into(),
        device: Device::generate(&mut rand::rngs::StdRng::seed_from_u64(9), ""),
        resources: core.profile_service().new_resources().into(),
        exit: "none".into(),
        server: Some(server.id.to_string()),
        runtime_mode: mode,
        folder: None,
        encrypted,
        persona_enabled: false,
        agents_enabled: true,
        vault_enabled: false,
    }
}

#[test]
fn create_profile_rejects_encryption_on_direct_host() {
    let dir = tempfile::tempdir().unwrap();
    let core = test_core(dir.path());
    let no_kvm = checked_server("vps-nokvm", "deploy", 21, Kvm::Missing, true);
    let with_kvm = checked_server("vps-kvm", "deploy", 22, Kvm::Usable, true);
    core.servers.save(&no_kvm).unwrap();
    core.servers.save(&with_kvm).unwrap();

    for (srv, mode) in [(&no_kvm, None), (&with_kvm, Some(ServerMode::DirectHost))] {
        let err = create_profile_in_core(&core, req(&core, "EncDirect", srv, mode, true)).unwrap_err();
        assert_eq!(err.code, crate::error::Code::DirectHostUnsupported);
        assert_eq!(err.params["feature"], "disk encryption");
    }
    assert!(core.profile_service().list().unwrap().is_empty());
}

#[test]
fn create_profile_direct_host_aligns_or_rejects_server_user() {
    let dir = tempfile::tempdir().unwrap();
    let core = test_core(dir.path());
    let ok_vps = checked_server("vps-ok", "deploy", 31, Kvm::Missing, false);
    let svc_vps = checked_server("vps-svc", "_svc", 32, Kvm::Missing, false);
    let reserved_vps = checked_server("vps-op", "operator", 33, Kvm::Missing, false);
    let kvm_svc = checked_server("kvm-svc", "_svc", 34, Kvm::Usable, false);
    for srv in [&ok_vps, &svc_vps, &reserved_vps, &kvm_svc] {
        core.servers.save(srv).unwrap();
    }

    let created = create_profile_in_core(&core, req(&core, "DirectOk", &ok_vps, None, false)).unwrap();
    assert!(created.is_direct_host());
    assert_eq!(created.device.user.as_str(), "deploy");

    // Root is allowed (with a warning on the page): the profile runs as root.
    let root_vps = checked_server("vps-root", "root", 35, Kvm::Missing, false);
    core.servers.save(&root_vps).unwrap();
    let as_root = create_profile_in_core(&core, req(&core, "DirectRoot", &root_vps, None, false)).unwrap();
    assert!(as_root.is_direct_host() && as_root.device.user.is_root());
    assert_eq!(as_root.device.user.home(), "/root");
    let kept = core.profile_service().get(&as_root.id).unwrap();
    assert!(kept.device.user.is_root(), "a stored root profile loads");

    for (srv, user) in [(&svc_vps, "_svc"), (&reserved_vps, "operator")] {
        let err = create_profile_in_core(&core, req(&core, "DirectBad", srv, None, false)).unwrap_err();
        assert_eq!(err.code, crate::error::Code::DirectHostUser);
        assert_eq!(err.params["user"], user);
        assert_eq!(err.params["name"], srv.name.as_str());
    }

    let microvm = create_profile_in_core(&core, req(&core, "VmOnSvc", &kvm_svc, None, false)).unwrap();
    assert!(!microvm.is_direct_host());
}
