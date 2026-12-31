#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

use std::num::NonZeroU16;
use std::path::PathBuf;
use std::sync::Arc;

use anclav_app::{BaseImage, BootMode, BootPlan, CpuIdentityUnsupported, MachineRuntime};
use anclav_domain::{
    Device, Exit, KeyName, Location, Profile, Server, ServerFacts, ServerHealth, ServerHost, ServerId,
    ServerKey, ServerName, ServerUser,
};
use anclav_vmm_client::spec;
use rand::SeedableRng;

use super::fakes::{EmptyVault, OneProfile, OneServer, TestMachines};
use crate::SshRemote;

fn server_with_health(machine: &str, kernel: &str) -> Server {
    let mut server = Server::new(
        ServerId::try_from("00112233aabbccdd").unwrap(),
        ServerName::try_from("linux-box").unwrap(),
        ServerHost::try_from("127.0.0.1").unwrap(),
        NonZeroU16::new(1).unwrap(),
        ServerUser::try_from("anclav").unwrap(),
        ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
    );
    let probe = format!(
        "os=Linux\nmachine={machine}\nkernel={kernel}\nkvm=usable\nfree_kib=52428800\n\
         systemd_user=yes\ngocryptfs=no\nlinger=yes\nswap=off\n"
    );
    server.health = ServerHealth::Checked {
        facts: ServerFacts::parse(&probe),
    };
    server
}

fn remote_profile(sid: &ServerId, persona_enabled: bool) -> Profile {
    let device = Device::generate(&mut rand::rngs::StdRng::seed_from_u64(99), "");
    let mut profile: Profile = serde_json::from_value(serde_json::json!({
        "id": "work", "name": "Work", "device": device,
        "resources": anclav_domain::Resources::default(), "device_revision": 1,
    }))
    .unwrap();
    profile.location = Location::Server(sid.clone());
    profile.persona_enabled = persona_enabled;
    profile
}

fn sample_plan(profile: &Profile) -> BootPlan {
    let image = BaseImage {
        id: "img".into(),
        rootfs: "/img/rootfs.raw".into(),
        kernel: "/img/vmlinuz".into(),
        initrd: "/img/initrd.img".into(),
        kernel_release: "6.12.0".into(),
        base_fs_uuid: "uuid".into(),
        system_layer: Some("/img/system.img".into()),
        browser_layer: None,
        guest_protocol: Some(1),
    };
    BootPlan::new(
        BootMode::Run,
        profile,
        Exit::None,
        &image,
        "/disk.raw".into(),
        "ssh-ed25519 AAAA".into(),
        "uuid",
    )
}

#[test]
fn start_rejects_persona_on_lts_or_x86_64_servers_before_ssh() {
    for (machine, kernel) in [("aarch64", "6.12.48-lts"), ("x86_64", "6.16.0")] {
        let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
        let run = dir.path().join("r");
        let server = server_with_health(machine, kernel);
        assert!(!server.health.supports_cpu_identity());
        let profile = remote_profile(&server.id, true);
        let plan = sample_plan(&profile);
        let id = profile.id.clone();
        let remote = Arc::new(SshRemote::new(
            PathBuf::from("/nonexistent-cli"),
            run.clone(),
            dir.path().to_path_buf(),
            |_| PathBuf::from("/nonexistent-known-hosts"),
        ));
        let machines = TestMachines::new(remote, OneProfile(profile), OneServer(server), EmptyVault, run, 1);

        let err = machines.start(&id, &plan).unwrap_err();
        let typed = err
            .downcast_ref::<CpuIdentityUnsupported>()
            .expect("must return typed CpuIdentityUnsupported");
        assert_eq!(typed.server, "linux-box");
        assert!(typed.to_string().contains("6.15"), "{typed}");
    }
}

#[test]
fn check_start_allowed_permits_arm64_6_15_with_persona_and_lts_without_persona() {
    let lts_arm64 = server_with_health("aarch64", "6.12.117+deb13-cloud-arm64");
    let no_persona = remote_profile(&lts_arm64.id, false);
    assert!(TestMachines::check_start_allowed(&no_persona.id, &no_persona, &lts_arm64).is_ok());

    let mut root_server = lts_arm64.clone();
    root_server.user = ServerUser::try_from("root").unwrap();
    assert!(root_server.is_root());
    assert!(TestMachines::check_start_allowed(&no_persona.id, &no_persona, &root_server).is_ok());

    let plan = sample_plan(&no_persona);
    let spec = spec::vm_spec(&plan, Vec::new());
    assert_eq!(spec.midr, None);
    assert_eq!(spec.id_caps, None);

    let modern_arm64 = server_with_health("aarch64", "6.15.2-arm64");
    assert!(modern_arm64.health.supports_cpu_identity());
    let with_persona = remote_profile(&modern_arm64.id, true);
    assert!(TestMachines::check_start_allowed(&with_persona.id, &with_persona, &modern_arm64).is_ok());

    let identity_plan = sample_plan(&with_persona);
    let identity_spec = spec::vm_spec(&identity_plan, Vec::new());
    assert_eq!(identity_spec.midr, Some(with_persona.device.cpu.midr()));
    assert_eq!(
        identity_spec.id_caps,
        Some(with_persona.device.cpu.features_model().caps.as_array())
    );
}

#[test]
fn start_fails_fast_when_local_image_arch_mismatches_server_arch() {
    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let run = dir.path().join("r");
    let mut server = server_with_health("x86_64", "6.12.0");
    server.arch = Some(anclav_domain::Arch::X86_64);
    let profile = remote_profile(&server.id, false);
    let mut plan = sample_plan(&profile);
    plan.cmdline = "BOOT_IMAGE=/boot/vmlinuz-6.12.117+deb13-cloud-arm64 root=UUID=u ro".into();
    let id = profile.id.clone();
    let remote = Arc::new(SshRemote::new(
        PathBuf::from("/nonexistent-cli"),
        run.clone(),
        dir.path().to_path_buf(),
        |_| PathBuf::from("/nonexistent-known-hosts"),
    ));
    let machines = TestMachines::new(remote, OneProfile(profile), OneServer(server), EmptyVault, run, 1);

    let err = machines.start(&id, &plan).unwrap_err();
    assert!(
        err.to_string().contains("architecture"),
        "expected fast arch mismatch error before SSH: {err}"
    );

    // Cross-arch spec derivation uses target server arch, never host cfg!(target_arch).
    let x86_spec = spec::vm_spec_for_arch(&plan, Vec::new(), anclav_domain::Arch::X86_64);
    assert_eq!(x86_spec.kernel.format, anclav_vmm_protocol::KernelFormat::Elf);
    let arm_spec = spec::vm_spec_for_arch(&plan, Vec::new(), anclav_domain::Arch::Arm64);
    assert_eq!(arm_spec.kernel.format, anclav_vmm_protocol::KernelFormat::Raw);
}

#[test]
fn start_rejects_ssh_exit_targeting_routed_server_before_ssh() {
    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let run = dir.path().join("r");
    let mut server = server_with_health("x86_64", "6.12.0");
    server.host = ServerHost::try_from("198.51.100.10").unwrap();
    server.port = NonZeroU16::new(22).unwrap();
    server.route = "socks5://127.0.0.1:1080".parse::<Exit>().unwrap().split().0;
    let profile = remote_profile(&server.id, false);
    let mut plan = sample_plan(&profile);
    let mut ssh = anclav_domain::SshExit {
        host: "::ffff:198.51.100.10".into(),
        port: 22,
        user: anclav_domain::TUNNEL_USER.into(),
        host_key: String::new(),
        names: anclav_domain::ProxyNames::Proxy,
        private_key: String::new(),
        passphrase: None,
        server: None,
        jump: None,
    };
    plan.network.exit = Exit::Ssh(Box::new(ssh.clone()));
    let id = profile.id.clone();
    let remote = Arc::new(SshRemote::new(
        PathBuf::from("/nonexistent-cli"),
        run.clone(),
        dir.path().to_path_buf(),
        |_| PathBuf::from("/nonexistent-known-hosts"),
    ));
    let machines = TestMachines::new(remote, OneProfile(profile), OneServer(server), EmptyVault, run, 1);
    let err = machines.start(&id, &plan).unwrap_err();
    assert!(err.to_string().contains("saved server route"), "{err}");

    ssh.host = "target.internal".into();
    ssh.jump = Some(Box::new(anclav_domain::SshJumpHost {
        host: "::ffff:198.51.100.10".into(),
        port: 22,
        user: anclav_domain::TUNNEL_USER.into(),
        host_key: String::new(),
        private_key: String::new(),
        passphrase: None,
    }));
    plan.network.exit = Exit::Ssh(Box::new(ssh));
    let err = machines.start(&id, &plan).unwrap_err();
    assert!(err.to_string().contains("saved server route"), "{err}");
}
