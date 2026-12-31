use anclav_domain::{Component, Harness};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::fakes::{FakeHost, FakeStore, FakeVault};
use crate::profiles::ProfileService;

fn test_image() -> BaseImage {
    BaseImage {
        id: "img".into(),
        rootfs: "/img/rootfs.raw".into(),
        kernel: "/img/vmlinuz".into(),
        initrd: "/img/initrd.img".into(),
        kernel_release: "6.12.0".into(),
        base_fs_uuid: "uuid".into(),
        system_layer: Some("/img/system.img".into()),
        browser_layer: Some("/img/browser.img".into()),
        guest_protocol: Some(1),
    }
}

#[test]
fn cmdline_looks_like_a_debian_install() {
    assert_eq!(
        kernel_cmdline(
            "6.12.117+deb13-cloud-arm64",
            "5b1d2e3f-4a5b-4c6d-8e7f-9a0b1c2d3e4f"
        ),
        "BOOT_IMAGE=/boot/vmlinuz-6.12.117+deb13-cloud-arm64 \
         root=UUID=5b1d2e3f-4a5b-4c6d-8e7f-9a0b1c2d3e4f ro console=hvc0 quiet"
    );
}

#[test]
fn boot_plan_uses_per_profile_non_qemu_addressing() {
    let (store, vault) = (FakeStore::default(), FakeVault::default());
    let svc = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(11);
    let p = svc.create("Alpha", &mut rng).unwrap();
    let other = svc.create("Beta", &mut rng).unwrap();
    let img = test_image();

    let plan = BootPlan::new(
        BootMode::Run,
        &p,
        Exit::None,
        &img,
        "/disk".into(),
        "ssh-ed25519 A".into(),
        "uuid",
    );
    let other_plan = BootPlan::new(
        BootMode::Run,
        &other,
        Exit::None,
        &img,
        "/disk-b".into(),
        "ssh-ed25519 B".into(),
        "uuid-b",
    );
    assert_eq!(
        plan.network.addressing,
        GuestAddressing::for_profile(p.id.as_str(), &p.device.machine_id).with_mtu(Exit::None.guest_mtu())
    );
    assert_ne!(plan.network.addressing, GuestAddressing::QEMU_USER);
    assert_ne!(other_plan.network.addressing, GuestAddressing::QEMU_USER);
    assert_ne!(plan.network.addressing, other_plan.network.addressing);
}

#[test]
fn boot_plan_scopes_browser_and_harness_env_to_enabled_components() {
    let (store, vault) = (FakeStore::default(), FakeVault::default());
    let svc = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(12);
    let mut p = svc.create("Scoped", &mut rng).unwrap();
    let img = test_image();

    // Default profile: browser off, no harnesses installed.
    let plan = BootPlan::new(
        BootMode::Run,
        &p,
        Exit::None,
        &img,
        "/disk".into(),
        "ssh-ed25519 A".into(),
        "uuid",
    );
    let has = |vars: &[EnvVar], name: &str| vars.iter().any(|v| v.name() == name);
    assert!(!has(&plan.guest.environment, "BROWSER"));
    assert!(
        plan.guest
            .environment
            .iter()
            .any(|v| v.to_string() == "DO_NOT_TRACK=1")
    );
    assert!(!has(
        &plan.guest.environment,
        "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC"
    ));
    assert!(!has(&plan.guest.environment, "KIMI_DISABLE_TELEMETRY"));
    assert!(!has(&plan.guest.environment, "T3CODE_TELEMETRY_ENABLED"));
    assert!(!has(&plan.guest.environment, "ORCA_TELEMETRY_DISABLED"));

    // Enable browser + install Claude Code only: BROWSER and Claude vars appear, uninstalled harnesses stay absent.
    p.components.set(Component::Browser, true);
    p.harnesses
        .insert(Harness::ClaudeCode, "2.1.337".to_owned());
    let enabled = BootPlan::new(
        BootMode::Run,
        &p,
        Exit::None,
        &img,
        "/disk".into(),
        "ssh-ed25519 A".into(),
        "uuid",
    );
    assert!(
        enabled
            .guest
            .environment
            .iter()
            .any(|v| v.name() == "BROWSER" && v.value() == BROWSER_OPENER)
    );
    assert!(
        enabled
            .guest
            .environment
            .iter()
            .any(|v| v.to_string() == "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1")
    );
    assert!(
        enabled
            .guest
            .environment
            .iter()
            .any(|v| v.to_string() == "DISABLE_GROWTHBOOK=1")
    );
    assert!(!has(&enabled.guest.environment, "KIMI_DISABLE_TELEMETRY"));
    assert!(!has(&enabled.guest.environment, "OPENCODE_DISABLE_AUTOUPDATE"));

    // DirectHost environment also scopes preset vars to installed harnesses and omits BROWSER.
    let direct_env = direct_host_environment(&p);
    assert!(!has(&direct_env, "BROWSER"));
    assert!(direct_env.iter().any(|v| v.to_string() == "DISABLE_GROWTHBOOK=1"));
    assert!(!has(&direct_env, "KIMI_DISABLE_TELEMETRY"));
}
