#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

use std::num::NonZeroU16;
use std::path::PathBuf;
use std::sync::Arc;

use anclav_app::{
    AdapterError, BaseImage, BootMode, BootPlan, CpuSpoofUnsupported, MachineRuntime, MachineState,
    ProfileLock, ProfileStore, SecretVault, ServerStore, ServerVault, UnreadableProfile,
};
use anclav_domain::{
    Device, Exit, KeyName, Location, Profile, ProfileId, ProfileSecrets, Server, ServerFacts, ServerHealth,
    ServerHost, ServerId, ServerKey, ServerName, ServerSecrets, ServerUser, VaultId,
};
use anclav_vmm_client::spec;
use rand::SeedableRng;

use super::RemoteMachines;
use crate::SshRemote;

type PortResult<T> = Result<T, AdapterError>;

struct OneProfile(Profile);
impl ProfileStore for OneProfile {
    fn list(&self) -> PortResult<Vec<Profile>> {
        Ok(vec![self.0.clone()])
    }
    fn unreadable(&self) -> PortResult<Vec<UnreadableProfile>> {
        Ok(Vec::new())
    }
    fn load(&self, id: &ProfileId) -> PortResult<Option<Profile>> {
        Ok((id == &self.0.id).then(|| self.0.clone()))
    }
    fn save(&self, _: &Profile) -> PortResult<()> {
        unreachable!()
    }
    fn create(&self, _: &Profile) -> PortResult<bool> {
        unreachable!()
    }
    fn lock(&self, _: &ProfileId) -> PortResult<ProfileLock> {
        Ok(ProfileLock::new(()))
    }
    fn delete(&self, _: &ProfileId) -> PortResult<()> {
        unreachable!()
    }
    fn state(&self, _: &ProfileId) -> PortResult<MachineState> {
        Ok(MachineState::default())
    }
    fn set_state(&self, _: &ProfileId, _: &MachineState) -> PortResult<()> {
        Ok(())
    }
}

struct OneServer(Server);
impl ServerStore for OneServer {
    fn list(&self) -> PortResult<Vec<Server>> {
        Ok(vec![self.0.clone()])
    }
    fn save(&self, _: &Server) -> PortResult<()> {
        unreachable!()
    }
    fn delete(&self, _: &ServerId) -> PortResult<()> {
        unreachable!()
    }
}

struct EmptyVault;
impl ServerVault for EmptyVault {
    fn get(&self, _: &ServerId) -> PortResult<ServerSecrets> {
        Ok(ServerSecrets::default())
    }
    fn set(&self, _: &ServerId, _: &ServerSecrets) -> PortResult<()> {
        unreachable!()
    }
}
impl SecretVault for EmptyVault {
    fn get(&self, _: &VaultId) -> PortResult<ProfileSecrets> {
        Ok(ProfileSecrets::default())
    }
    fn set(&self, _: &VaultId, _: &ProfileSecrets) -> PortResult<()> {
        unreachable!()
    }
    fn keys(&self) -> PortResult<Vec<VaultId>> {
        Ok(Vec::new())
    }
}

type TestMachines = RemoteMachines<OneProfile, OneServer, EmptyVault>;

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
    let device = Device::generate(&mut rand::rngs::StdRng::seed_from_u64(99));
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
        assert!(!server.health.supports_cpu_spoof());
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
            .downcast_ref::<CpuSpoofUnsupported>()
            .expect("must return typed CpuSpoofUnsupported");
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
    assert!(modern_arm64.health.supports_cpu_spoof());
    let with_persona = remote_profile(&modern_arm64.id, true);
    assert!(TestMachines::check_start_allowed(&with_persona.id, &with_persona, &modern_arm64).is_ok());

    let spoof_plan = sample_plan(&with_persona);
    let spoof_spec = spec::vm_spec(&spoof_plan, Vec::new());
    assert_eq!(spoof_spec.midr, Some(with_persona.device.cpu.midr()));
    assert_eq!(
        spoof_spec.id_caps,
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
