use super::*;
use rand::SeedableRng;

#[test]
fn ids_are_path_safe() {
    assert!(ProfileId::try_from("client-a").is_ok());
    for bad in ["", "../x", "A", "a/b", "-a", &"a".repeat(41)] {
        assert_eq!(ProfileId::try_from(bad), Err(ProfileIdError), "{bad}");
    }
}

fn sample_profile(rng: &mut rand::rngs::StdRng) -> Profile {
    Profile {
        id: ProfileId::try_from("client-a").unwrap(),
        name: "Client A".into(),
        device: Device::generate(rng, ""),
        resources: Resources::default(),
        device_revision: 1,
        exit: PublicExit::None,
        entry: EntryOverride::default(),
        exit_pin: ExitPin::Off,
        projects: vec![],
        presets: Presets::default(),
        browser: None,
        components: Components::default(),
        vault_id: None,
        harnesses: BTreeMap::new(),
        signs_in: BTreeSet::new(),
        accounts: BTreeMap::new(),
        forget_other_accounts: false,
        providers: BTreeSet::new(),
        endpoints: vec![],
        endpoint_keys: BTreeSet::new(),
        claude_code_endpoint: None,
        variables: BTreeSet::new(),
        location: Location::Local,
        runtime_mode: ServerMode::MicroVm,
        encrypted: false,
        journal: JournalSettings::default(),
        folder: None,
        icon: None,
        color: None,
        host_build_mode: HostBuildMode::Off,
        persona_enabled: false,
        agents_enabled: false,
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
fn profiles_without_folder_field_deserialize_as_none() {
    let mut rng = rand::rngs::StdRng::seed_from_u64(1);
    let profile = sample_profile(&mut rng);
    let mut json: serde_json::Value = serde_json::to_value(&profile).unwrap();
    assert!(json.get("folder").is_none());
    assert!(json.get("icon").is_none());
    assert!(json.get("color").is_none());
    assert!(json.get("exit_pin").is_none());
    assert!(json.get("encrypted").is_none());
    assert!(json.get("host_build_mode").is_none());
    assert!(json.get("host_build_enabled").is_none());
    assert!(json.get("pinned_ports").is_none());
    assert!(json.get("notes").is_none());
    assert!(json.get("tags").is_none());
    assert_eq!(json.get("persona_enabled"), Some(&serde_json::Value::Bool(false)));
    assert_eq!(json.get("agents_enabled"), Some(&serde_json::Value::Bool(false)));
    assert_eq!(json.get("vault_enabled"), Some(&serde_json::Value::Bool(false)));
    let parsed: Profile = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(parsed.folder, None);
    assert_eq!(parsed.icon, None);
    assert_eq!(parsed.color, None);
    assert_eq!(parsed.exit_pin, ExitPin::Off);
    assert!(!parsed.encrypted);
    assert_eq!(parsed.host_build_mode, HostBuildMode::Off);
    assert!(!parsed.persona_enabled);
    assert!(!parsed.agents_enabled);
    assert!(!parsed.vault_enabled);
    assert!(parsed.pinned_ports.is_empty());
    assert_eq!(parsed.notes, None);
    assert!(parsed.tags.is_empty());
    let mut legacy = json.clone();
    legacy.as_object_mut().unwrap().remove("persona_enabled");
    legacy.as_object_mut().unwrap().remove("agents_enabled");
    legacy.as_object_mut().unwrap().remove("vault_enabled");
    let parsed_legacy: Profile = serde_json::from_value(legacy).unwrap();
    assert!(parsed_legacy.persona_enabled);
    assert!(parsed_legacy.agents_enabled);
    assert!(!parsed_legacy.vault_enabled);
    let fid = FolderId::generate(&mut rng);
    json["folder"] = serde_json::Value::String(fid.to_string());
    json["icon"] = serde_json::Value::String("rocket".into());
    json["color"] = serde_json::Value::String("copper".into());
    json["exit_pin"] = serde_json::json!({"mode": "country", "expected": "NL"});
    json["encrypted"] = serde_json::Value::Bool(true);
    json["host_build_enabled"] = serde_json::Value::Bool(true);
    json["persona_enabled"] = serde_json::Value::Bool(true);
    json["agents_enabled"] = serde_json::Value::Bool(true);
    json["pinned_ports"] = serde_json::json!([8000, 0, 22, 2222, 5900, 3000, 8000]);
    json["notes"] = serde_json::Value::String("  Client staging\r\n\x00note  ".into());
    json["tags"] = serde_json::json!(["Work", "rust", "WORK", "bad,tag"]);
    let with_folder: Profile = serde_json::from_value(json).unwrap();
    assert_eq!(with_folder.folder, Some(fid));
    assert_eq!(with_folder.icon, Some(ProfileIcon::Rocket));
    assert_eq!(with_folder.color, Some(ProfileColor::Copper));
    let mut explicit_defaults = serde_json::to_value(&profile).unwrap();
    explicit_defaults["icon"] = serde_json::Value::String("box".into());
    explicit_defaults["color"] = serde_json::Value::String("default".into());
    let normalized: Profile = serde_json::from_value(explicit_defaults).unwrap();
    assert_eq!((normalized.icon, normalized.color), (None, None));
    assert!(with_folder.encrypted);
    assert_eq!(with_folder.host_build_mode, HostBuildMode::Restricted);
    assert!(with_folder.persona_enabled);
    assert!(with_folder.agents_enabled);
    assert_eq!(with_folder.pinned_ports, vec![3000, 8000]);
    assert_eq!(with_folder.notes.as_deref(), Some("Client staging\nnote"));
    assert_eq!(with_folder.tags, vec!["work", "rust"]);
    assert_eq!(
        with_folder.exit_pin,
        ExitPin::Country {
            expected: Some("NL".into())
        }
    );
}

#[test]
fn profile_host_build_mode_dual_field_precedence() {
    let mut rng = rand::rngs::StdRng::seed_from_u64(1);
    let mut profile = sample_profile(&mut rng);
    let mut legacy_off: serde_json::Value = serde_json::to_value(&profile).unwrap();
    legacy_off["host_build_enabled"] = serde_json::Value::Bool(false);
    assert_eq!(
        serde_json::from_value::<Profile>(legacy_off)
            .unwrap()
            .host_build_mode,
        HostBuildMode::Off
    );

    profile.host_build_mode = HostBuildMode::Full;
    let full_json: serde_json::Value = serde_json::to_value(&profile).unwrap();
    assert_eq!(
        full_json.get("host_build_mode"),
        Some(&serde_json::Value::String("full".into()))
    );
    assert!(full_json.get("host_build_enabled").is_none());
    assert_eq!(
        serde_json::from_value::<Profile>(full_json.clone())
            .unwrap()
            .host_build_mode,
        HostBuildMode::Full
    );

    let mut both_full = full_json.clone();
    both_full["host_build_enabled"] = serde_json::Value::Bool(false);
    assert_eq!(
        serde_json::from_value::<Profile>(both_full)
            .unwrap()
            .host_build_mode,
        HostBuildMode::Full
    );
    let mut both_off = full_json;
    both_off["host_build_mode"] = serde_json::Value::String("off".into());
    both_off["host_build_enabled"] = serde_json::Value::Bool(true);
    assert_eq!(
        serde_json::from_value::<Profile>(both_off)
            .unwrap()
            .host_build_mode,
        HostBuildMode::Off
    );
}

#[test]
fn a_boot_settles_only_the_sets_it_has_and_a_copy_forgets_the_others() {
    use crate::harness::{AccountSet, SlotName};
    let mut rng = rand::rngs::StdRng::seed_from_u64(7);
    let mut p = sample_profile(&mut rng);
    let name = |s: &str| SlotName::try_from(s.to_owned()).unwrap();
    let (set, _) = AccountSet::begin(name("Personal"), name("Work")).unwrap();
    p.accounts.insert(Harness::Codex, set);
    let boot = p.boot_accounts();
    assert!(!boot.forget, "an ordinary boot removes nothing");
    assert_eq!(boot.sets[0].harness, Harness::Codex);
    // The others fall back to the tool's own place, nothing named to go.
    assert!(
        boot.sets[1..]
            .iter()
            .all(|s| s.slots.is_empty() && s.remove.is_empty())
    );
    p.forget_other_accounts = true;
    let copy = p.boot_accounts();
    assert!(copy.forget);
    let harnesses: Vec<Harness> = copy.sets.iter().map(|s| s.harness).collect();
    assert_eq!(
        harnesses,
        [
            Harness::Codex,
            Harness::ClaudeCode,
            Harness::Antigravity,
            Harness::Copilot,
            Harness::Cursor,
            Harness::Kimi,
            Harness::OpenCode,
        ]
    );
    assert!(copy.sets[1..].iter().all(|s| s.slots.is_empty()));
    let json = serde_json::to_string(&p).unwrap();
    assert!(json.contains("\"Work\""), "kept with the profile: {json}");
    let back: Profile = serde_json::from_str(&json).unwrap();
    assert_eq!(back.accounts, p.accounts);
    assert!(back.forget_other_accounts);
    assert!(!serde_json::to_string(&copy).unwrap().contains("Work"));
}

#[test]
fn a_set_that_cannot_be_read_is_left_out_of_every_boot() {
    let mut rng = rand::rngs::StdRng::seed_from_u64(8);
    let p = sample_profile(&mut rng);
    let mut json: serde_json::Value = serde_json::to_value(&p).unwrap();
    json["accounts"] = serde_json::json!({"codex": {"slots": [], "active": 7}});
    let read: Profile = serde_json::from_value(json).unwrap();
    assert!(read.accounts.is_empty(), "the profile still loads");
    let boot = read.boot_accounts();
    assert!(
        !boot.forget,
        "its folders are left alone: only the pointer falls back"
    );
    assert!(
        boot.sets
            .iter()
            .all(|s| s.slots.is_empty() && s.remove.is_empty())
    );
}
