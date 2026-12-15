use anclav_domain::{CpuChoice, CpuModel, CpuModelId, Exit, Location};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::boot::{BootMode, BootPlan};
use crate::fakes::{FakeHost, FakeStore, FakeVault};
use crate::ports::{BaseImage, MachinePhase, MachineReach, MachineState, RuntimeStatus};
use crate::since_boot::SinceBoot;

fn test_image() -> BaseImage {
    BaseImage {
        id: "img".into(),
        rootfs: "/img/rootfs.raw".into(),
        kernel: "/img/vmlinuz".into(),
        initrd: "/img/initrd.img".into(),
        kernel_release: "6.12.0".into(),
        base_fs_uuid: "uuid".into(),
        system_layer: Some("/img/system.img".into()),
        browser_layer: None,
        guest_protocol: Some(1),
    }
}

#[test]
fn new_profiles_default_persona_off_and_toggle_persists() {
    let (store, vault) = (FakeStore::default(), FakeVault::default());
    let svc = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(42);

    let default_profile = svc.create("Default", &mut rng).unwrap();
    assert!(!default_profile.persona_enabled);

    let opted_in = svc
        .create_in_folder_with_persona(
            "Persona",
            svc.draw(&mut rng),
            svc.new_resources(),
            Location::Local,
            None,
            true,
        )
        .unwrap();
    assert!(opted_in.persona_enabled);

    let turned_on = svc.set_persona_enabled(&default_profile.id, true).unwrap();
    assert!(turned_on.persona_enabled);
    assert!(svc.get(&default_profile.id).unwrap().persona_enabled);

    let turned_off = svc.set_persona_enabled(&default_profile.id, false).unwrap();
    assert!(!turned_off.persona_enabled);
    assert!(!svc.get(&default_profile.id).unwrap().persona_enabled);
}

#[test]
fn boot_plan_uses_neutral_cpu_when_persona_is_off_and_custom_when_on() {
    let (store, vault) = (FakeStore::default(), FakeVault::default());
    let svc = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(43);

    let mut device = svc.draw(&mut rng);
    device.cpu = CpuChoice::Model(CpuModelId::Kunpeng920);
    let off = svc
        .create_in_folder_with_persona("Off", device, svc.new_resources(), Location::Local, None, false)
        .unwrap();
    let img = test_image();
    let plan_off = BootPlan::new(
        BootMode::Run,
        &off,
        Exit::None,
        &img,
        "/disk".into(),
        "ssh-ed25519 A".into(),
        "uuid",
    );
    #[cfg(target_os = "macos")]
    {
        let neutral = CpuModel::get(CpuModelId::NeoverseN1);
        assert_eq!(plan_off.midr, Some(neutral.midr()));
        assert_eq!(plan_off.id_caps, Some(neutral.caps.as_array()));
    }
    #[cfg(not(target_os = "macos"))]
    {
        assert_eq!(plan_off.midr, None);
        assert_eq!(plan_off.id_caps, None);
    }

    let on = svc.set_persona_enabled(&off.id, true).unwrap();
    let plan_on = BootPlan::new(
        BootMode::Run,
        &on,
        Exit::None,
        &img,
        "/disk".into(),
        "ssh-ed25519 A".into(),
        "uuid",
    );
    let kunpeng = CpuModel::get(CpuModelId::Kunpeng920);
    assert_eq!(plan_on.midr, Some(kunpeng.midr()));
    assert_eq!(plan_on.id_caps, Some(kunpeng.caps.as_array()));

    // Remote server profiles omit MIDR_EL1 / ID_CAP overrides when persona is off
    // so Linux < 6.15 LTS kernels and x86_64 servers boot cleanly.
    let sid = anclav_domain::ServerId::try_from("00112233aabbccdd").unwrap();
    let mut remote_off = off.clone();
    remote_off.location = Location::Server(sid);
    let remote_plan_off = BootPlan::new(
        BootMode::Run,
        &remote_off,
        Exit::None,
        &img,
        "/disk".into(),
        "ssh-ed25519 A".into(),
        "uuid",
    );
    assert_eq!(remote_plan_off.midr, None);
    assert_eq!(remote_plan_off.id_caps, None);

    let mut remote_on = remote_off;
    remote_on.persona_enabled = true;
    let remote_plan_on = BootPlan::new(
        BootMode::Run,
        &remote_on,
        Exit::None,
        &img,
        "/disk".into(),
        "ssh-ed25519 A".into(),
        "uuid",
    );
    assert_eq!(remote_plan_on.midr, Some(kunpeng.midr()));
    assert_eq!(remote_plan_on.id_caps, Some(kunpeng.caps.as_array()));
}

#[test]
fn since_boot_flags_persona_toggle_when_running() {
    let (store, vault) = (FakeStore::default(), FakeVault::default());
    let svc = ProfileService::new(&store, &FakeHost, &vault);
    let p = svc.create("Run", &mut StdRng::seed_from_u64(44)).unwrap();
    let running = RuntimeStatus::Running {
        phase: MachinePhase::Ready,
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
        reach: MachineReach::Local,
        ports: vec![],
    };
    let booted = MachineState {
        persona_enabled: Some(false),
        ..MachineState::default()
    };
    assert!(!SinceBoot::of(&p, &running, &booted).any());
    let toggled = svc.set_persona_enabled(&p.id, true).unwrap();
    let diff = SinceBoot::of(&toggled, &running, &booted);
    assert!(diff.persona);
    assert!(diff.any());

    // Legacy state.json (`persona_enabled: None`) booted before the flag existed
    // (persona was always on), so disabling persona flags restart needed.
    let legacy_booted = MachineState::default();
    let legacy_diff = SinceBoot::of(&p, &running, &legacy_booted);
    assert!(legacy_diff.persona);
    assert!(legacy_diff.any());
}

#[test]
fn agents_module_defaults_on_and_toggle_preserves_saved_providers_and_harnesses() {
    use anclav_domain::{Endpoint, EndpointKind, EndpointName, EndpointUrl, Harness, ModelId, Provider};

    let (store, vault) = (FakeStore::default(), FakeVault::default());
    let svc = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(45);

    let default_profile = svc.create("Coding", &mut rng).unwrap();
    assert!(default_profile.agents_enabled);

    let safe_account = svc
        .create_in_folder_with_options(
            "SafeAccount",
            svc.draw(&mut rng),
            svc.new_resources(),
            Location::Local,
            None,
            NewProfileOptions {
                persona_enabled: true,
                agents_enabled: false,
                vault_enabled: true,
                ..NewProfileOptions::default()
            },
        )
        .unwrap();
    assert!(!safe_account.agents_enabled);
    assert!(safe_account.persona_enabled);

    // Populate harnesses, provider keys, and custom endpoints, then disable AI agents:
    // none of the saved configuration may be deleted.
    let mut populated = default_profile.clone();
    populated.harnesses.insert(Harness::ClaudeCode, "1.0.0".into());
    populated.providers.insert(Provider::Anthropic);
    populated.endpoints.push(
        Endpoint::new(
            EndpointName::try_from("local-llm".to_owned()).unwrap(),
            EndpointKind::OpenAi,
            EndpointUrl::try_from("https://llm.example/v1".to_owned()).unwrap(),
            vec![ModelId::try_from("model-a".to_owned()).unwrap()],
        )
        .unwrap(),
    );
    store.save(&populated).unwrap();

    let off = svc.set_agents_enabled(&default_profile.id, false).unwrap();
    assert!(!off.agents_enabled);
    assert_eq!(
        off.harnesses.get(&Harness::ClaudeCode).map(String::as_str),
        Some("1.0.0")
    );
    assert!(off.providers.contains(&Provider::Anthropic));
    assert_eq!(off.endpoints.len(), 1);

    let back_on = svc.set_agents_enabled(&default_profile.id, true).unwrap();
    assert!(back_on.agents_enabled);
    assert_eq!(back_on.harnesses, populated.harnesses);
    assert_eq!(back_on.providers, populated.providers);
    assert_eq!(back_on.endpoints, populated.endpoints);
}

#[test]
fn set_appearance_persists_and_normalizes_defaults() {
    use anclav_domain::{ProfileColor, ProfileIcon};

    let (store, vault) = (FakeStore::default(), FakeVault::default());
    let svc = ProfileService::new(&store, &FakeHost, &vault);
    let p = svc.create("Styled", &mut StdRng::seed_from_u64(46)).unwrap();
    assert_eq!((p.icon, p.color), (None, None));

    let styled = svc
        .set_appearance(&p.id, Some(ProfileIcon::Rocket), Some(ProfileColor::Copper))
        .unwrap();
    assert_eq!(
        (styled.icon, styled.color),
        (Some(ProfileIcon::Rocket), Some(ProfileColor::Copper))
    );
    let reloaded = svc.get(&p.id).unwrap();
    assert_eq!(
        (reloaded.icon, reloaded.color),
        (Some(ProfileIcon::Rocket), Some(ProfileColor::Copper))
    );

    let reset = svc
        .set_appearance(&p.id, Some(ProfileIcon::Box), Some(ProfileColor::Default))
        .unwrap();
    assert_eq!((reset.icon, reset.color), (None, None));
}

#[test]
fn agents_disabled_profile_does_not_block_copilot_telemetry_hosts() {
    use anclav_domain::{BlockedBy, Harness, PresetChange, Presets};

    let (store, vault) = (FakeStore::default(), FakeVault::default());
    let svc = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(47);
    let img = test_image();

    // New profile created with AI agents off keeps Presets::default() so enabling
    // agents later automatically protects them, while blocking nothing while off.
    let browser_only = svc
        .create_in_folder_with_options(
            "BrowserOnly",
            svc.draw(&mut rng),
            svc.new_resources(),
            Location::Local,
            None,
            NewProfileOptions {
                persona_enabled: false,
                agents_enabled: false,
                vault_enabled: false,
                ..NewProfileOptions::default()
            },
        )
        .unwrap();
    assert_eq!(browser_only.presets, Presets::default());
    let plan = BootPlan::new(
        BootMode::Run,
        &browser_only,
        Exit::None,
        &img,
        "/disk".into(),
        "ssh-ed25519 A".into(),
        "uuid",
    );
    assert!(plan.network.blocked.is_empty());

    // Turning AI agents on later automatically enables harness presets.
    let agents_on = svc.set_agents_enabled(&browser_only.id, true).unwrap();
    let plan_on = BootPlan::new(
        BootMode::Run,
        &agents_on,
        Exit::None,
        &img,
        "/disk".into(),
        "ssh-ed25519 A".into(),
        "uuid",
    );
    assert!(
        plan_on
            .network
            .blocked
            .iter()
            .any(|(h, _)| h.as_str() == "collector.github.com")
    );
    assert!(
        plan_on
            .network
            .blocked
            .iter()
            .any(|(h, _)| h.as_str() == "statsig.anthropic.com")
    );

    // Existing profile with agents toggled off suppresses harness presets in boot
    // plans while preserving custom hosts and saved explicit preset toggles.
    let coding = svc.create("Coding", &mut rng).unwrap();
    let coding = svc
        .change_presets(
            &coding.id,
            &[
                PresetChange::Set {
                    preset: Harness::Codex,
                    on: false,
                },
                PresetChange::Block {
                    host: "tracker.example.com".parse().unwrap(),
                },
            ],
        )
        .unwrap();
    let off = svc.set_agents_enabled(&coding.id, false).unwrap();
    let plan_off = BootPlan::new(
        BootMode::Run,
        &off,
        Exit::None,
        &img,
        "/disk".into(),
        "ssh-ed25519 A".into(),
        "uuid",
    );
    assert_eq!(
        plan_off.network.blocked,
        vec![("tracker.example.com".parse().unwrap(), BlockedBy::List)]
    );
    // Turning agents back on restores the user's explicit preset configuration.
    let back_on = svc.set_agents_enabled(&coding.id, true).unwrap();
    assert!(!back_on.presets.is_on(Harness::Codex));
    assert!(back_on.presets.is_on(Harness::Copilot));
}

#[test]
fn since_boot_flags_agents_toggle_even_when_all_presets_are_manually_off() {
    use anclav_domain::{Harness, PresetChange};

    let (store, vault) = (FakeStore::default(), FakeVault::default());
    let svc = ProfileService::new(&store, &FakeHost, &vault);
    let mut p = svc.create("AllOff", &mut StdRng::seed_from_u64(48)).unwrap();
    let all_off: Vec<PresetChange> = Harness::with_presets()
        .map(|preset| PresetChange::Set { preset, on: false })
        .collect();
    p = svc.change_presets(&p.id, &all_off).unwrap();
    let running = RuntimeStatus::Running {
        phase: MachinePhase::Ready,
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
        reach: MachineReach::Local,
        ports: vec![],
    };
    let booted = MachineState {
        presets: Some(p.presets.effective(true)),
        persona_enabled: Some(p.persona_enabled),
        agents_enabled: Some(true),
        ..MachineState::default()
    };
    assert!(!SinceBoot::of(&p, &running, &booted).any());
    let off = svc.set_agents_enabled(&p.id, false).unwrap();
    let diff = SinceBoot::of(&off, &running, &booted);
    assert!(diff.presets, "agents_enabled change must flag restart needed");
    assert!(diff.any());
}
