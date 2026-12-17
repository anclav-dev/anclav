use super::*;
use crate::{ApiKey, EntryRoute, ExitSecrets, FolderId, Location, ProxyNames, ServerId, WireGuard};
use rand::SeedableRng;

const TEST_WG_PRIVATE: &str = "yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=";
const TEST_WG_PUBLIC: &str = "xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=";

fn sample_limits() -> ResourceLimits {
    ResourceLimits {
        max_cores: 4,
        max_memory_mib: 4096,
        comfortable_memory_mib: 3072,
        max_disk_mib: 32768,
        comfortable_disk_mib: 16384,
    }
}

fn sample_wg_exit() -> (PublicExit, ExitSecrets) {
    let conf = format!(
        "[Interface]\nPrivateKey = {TEST_WG_PRIVATE}\nAddress = 10.66.0.2/32\n\
         [Peer]\nPublicKey = {TEST_WG_PUBLIC}\nEndpoint = vpn.example.com:51820\nAllowedIPs = 0.0.0.0/0\n"
    );
    crate::Exit::WireGuard(Box::new(WireGuard::from_conf(&conf).unwrap())).split()
}

fn sample_profile() -> Profile {
    let mut rng = rand::rngs::StdRng::seed_from_u64(42);
    Profile {
        id: ProfileId::try_from("work").unwrap(),
        name: "Work".into(),
        device: Device::generate(&mut rng, ""),
        resources: Resources {
            cores: 8,
            memory_mib: 8192,
            disk_mib: 65536,
        },
        device_revision: 2,
        exit: PublicExit::Socks5(PublicProxy {
            host: "proxy.example".into(),
            port: 1080,
            user: Some("alice".into()),
            names: ProxyNames::Proxy,
        }),
        entry: EntryOverride::Custom(EntryRoute::SshServer {
            server_id: ServerId::try_from("0123456789abcdef").unwrap(),
        }),
        exit_pin: ExitPin::Country {
            expected: Some("NL".into()),
        },
        projects: Vec::new(),
        presets: Presets::default(),
        browser: None,
        components: Components::default(),
        vault_id: Some(VaultId::generate(&mut rng)),
        harnesses: BTreeMap::from([(Harness::ClaudeCode, "1.0.0".into())]),
        signs_in: BTreeSet::new(),
        accounts: BTreeMap::new(),
        forget_other_accounts: false,
        providers: BTreeSet::from([Provider::Anthropic]),
        endpoints: Vec::new(),
        endpoint_keys: BTreeSet::new(),
        claude_code_endpoint: None,
        variables: BTreeSet::new(),
        location: Location::Server(ServerId::try_from("0123456789abcdef").unwrap()),
        runtime_mode: crate::server::ServerMode::MicroVm,
        encrypted: true,
        journal: JournalSettings::default(),
        folder: Some(FolderId::generate(&mut rng)),
        host_build_mode: crate::host_build_mode::HostBuildMode::Restricted,
        persona_enabled: true,
        agents_enabled: true,
        vault_enabled: false,
        pinned_ports: vec![3000],
        ephemeral: false,
        ephemeral_expires_at: None,
        icon: None,
        color: None,
        notes: Some("Staging box".into()),
        tags: vec!["work".into(), "rust".into()],
        keep_awake: false,
    }
}

#[test]
fn passphrase_validation_enforces_min_and_max_bounds() {
    assert!(matches!(
        validate_bundle_passphrase("short"),
        Err(BundleError::PassphraseTooShort { min: 8 })
    ));
    assert_eq!(validate_bundle_passphrase("12345678"), Ok(()));
    assert!(matches!(
        validate_bundle_passphrase(&"a".repeat(BUNDLE_MAX_PASSPHRASE_BYTES + 1)),
        Err(BundleError::PassphraseTooLong { .. })
    ));
    assert_eq!(
        validate_unlock_passphrase(""),
        Err(BundleError::InvalidPassphraseOrCorrupt)
    );
}

#[test]
fn portable_profile_strips_host_bindings_and_clamps_disk_to_actual_bytes() {
    let p = sample_profile();
    let no_secrets = PortableProfile::from_profile(&p, p.exit.clone(), false, false);
    assert!(no_secrets.providers.is_empty());
    assert!(no_secrets.harnesses.is_empty());
    assert_eq!(no_secrets.entry, EntryOverride::Inherit);
    assert!(matches!(
        no_secrets.exit,
        PublicExit::Socks5(PublicProxy { user: None, .. })
    ));

    let mut with_all = PortableProfile::from_profile(&p, p.exit.clone(), true, true);
    // Forged huge declared disk_mib (500 GiB) must NOT bypass host limits when actual disk is 16 GiB.
    with_all.resources.disk_mib = 500 * 1024;
    let mut secs = ProfileSecrets {
        exit: ExitSecrets {
            proxy_password: Some("pw".into()),
            ..ExitSecrets::default()
        },
        ..ProfileSecrets::default()
    };
    secs.providers.insert(
        Provider::Anthropic,
        ApiKey::try_from("sk-ant-12345678".to_owned()).unwrap(),
    );
    let actual_16_gib = 16u64 * 1024 * 1024 * 1024;
    let (imported, kept) = with_all
        .into_profile(
            Some(secs),
            ProfileId::try_from("work-2").unwrap(),
            "Work (2)".into(),
            None,
            sample_limits(),
            Some(actual_16_gib),
        )
        .unwrap();
    assert_eq!(imported.location, Location::Local);
    assert!(!imported.encrypted);
    assert_eq!(
        imported.host_build_mode,
        crate::host_build_mode::HostBuildMode::Off
    );
    assert!(imported.pinned_ports.is_empty());
    assert!(imported.folder.is_none());
    assert_eq!(imported.resources.cores, 4);
    assert_eq!(imported.resources.memory_mib, 4096);
    assert_eq!(imported.resources.disk_mib, 32768);
    assert!(kept.providers.contains_key(&Provider::Anthropic));
    assert_eq!(kept.exit.proxy_password.as_deref(), Some("pw"));
}

#[test]
fn import_reconciles_phantom_secret_references_when_secrets_missing() {
    let p = sample_profile();
    let mut portable = PortableProfile::from_profile(&p, p.exit.clone(), true, false);
    portable
        .variables
        .insert(SecretName::try_from("MY_SECRET".to_owned()).unwrap());
    let (imported, kept) = portable
        .into_profile(
            None,
            ProfileId::try_from("work-no-sec").unwrap(),
            "Work No Sec".into(),
            None,
            sample_limits(),
            None,
        )
        .unwrap();
    assert!(imported.providers.is_empty());
    assert!(imported.endpoint_keys.is_empty());
    assert!(imported.variables.is_empty());
    assert!(matches!(
        imported.exit,
        PublicExit::Socks5(PublicProxy { user: None, .. })
    ));
    assert!(kept.is_empty());
}

#[test]
fn import_rejects_incompatible_entry_exit_and_invalid_proxy_hosts() {
    let p = sample_profile();
    let (wg_pub, wg_sec) = sample_wg_exit();
    let mut bad_combo = PortableProfile::from_profile(&p, wg_pub, true, false);
    bad_combo.entry = EntryOverride::Custom(EntryRoute::Tor { port: 9050 });
    let err = bad_combo
        .into_profile(
            Some(ProfileSecrets {
                exit: wg_sec,
                ..ProfileSecrets::default()
            }),
            ProfileId::try_from("bad-combo").unwrap(),
            "Bad".into(),
            None,
            sample_limits(),
            None,
        )
        .unwrap_err();
    assert_eq!(err, BundleError::InvalidFormat);

    let mut bad_proxy = PortableProfile::from_profile(&p, PublicExit::None, false, false);
    bad_proxy.exit = PublicExit::Http(PublicProxy {
        host: String::new(),
        port: 0,
        user: None,
        names: ProxyNames::Proxy,
    });
    assert_eq!(
        bad_proxy
            .into_profile(
                None,
                ProfileId::try_from("bad-proxy").unwrap(),
                "Bad Proxy".into(),
                None,
                sample_limits(),
                None,
            )
            .unwrap_err(),
        BundleError::InvalidFormat
    );
}

#[test]
fn portable_profile_preserves_notes_and_tags_and_loads_legacy_bundles() {
    let p = sample_profile();
    let portable = PortableProfile::from_profile(&p, PublicExit::None, false, false);
    assert_eq!(portable.notes.as_deref(), Some("Staging box"));
    assert_eq!(portable.tags, vec!["work", "rust"]);

    let mut json = serde_json::to_value(&portable).unwrap();
    let roundtrip: PortableProfile = serde_json::from_value(json.clone()).unwrap();
    let (imported, _) = roundtrip
        .into_profile(
            None,
            ProfileId::try_from("meta-ok").unwrap(),
            "Meta".into(),
            None,
            sample_limits(),
            None,
        )
        .unwrap();
    assert_eq!(imported.notes.as_deref(), Some("Staging box"));
    assert_eq!(imported.tags, vec!["work", "rust"]);

    // Legacy bundles without `notes`, `tags`, or `harness_permissions` deserialize cleanly.
    json.as_object_mut().unwrap().remove("notes");
    json.as_object_mut().unwrap().remove("tags");
    json.as_object_mut().unwrap().remove("harness_permissions");
    let legacy: PortableProfile = serde_json::from_value(json).unwrap();
    assert_eq!(legacy.notes, None);
    assert!(legacy.tags.is_empty());
    assert!(legacy.harness_permissions.is_empty());
}

#[test]
fn portable_profile_round_trips_harness_permissions() {
    let p = sample_profile();
    let mut perms = HarnessPermissions::default();
    perms.set(Harness::Codex, crate::PermissionMode::Auto);
    perms.set(Harness::ClaudeCode, crate::PermissionMode::FullAccess);
    let portable = PortableProfile::from_profile(&p, PublicExit::None, false, false)
        .with_harness_permissions(perms.clone());
    let json = serde_json::to_string(&portable).unwrap();
    let decoded: PortableProfile = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded.harness_permissions, perms);
}

fn make_endpoint(name: &str, kind: crate::EndpointKind, url: &str) -> Endpoint {
    Endpoint::new(
        EndpointName::try_from(name.to_owned()).unwrap(),
        kind,
        crate::EndpointUrl::try_from(url.to_owned()).unwrap(),
        Vec::new(),
    )
    .unwrap()
}

#[test]
fn bundle_strips_local_and_lan_endpoints_on_export_and_import_and_reconciles_keys() {
    use crate::EndpointKind;

    let cloud_anth = make_endpoint(
        "cloud-anth",
        EndpointKind::Anthropic,
        "https://api.example.com/v1",
    );
    let local_ollama = make_endpoint("my-local", EndpointKind::Local, "http://127.0.0.1:11434/v1");
    let lan_llm = make_endpoint("lanbox", EndpointKind::Lan, "http://192.168.1.50:8080/v1");

    let mut p = sample_profile();
    p.endpoints = vec![cloud_anth.clone(), local_ollama.clone(), lan_llm.clone()];
    p.endpoint_keys = BTreeSet::from([
        cloud_anth.name.clone(),
        local_ollama.name.clone(),
        lan_llm.name.clone(),
    ]);
    p.claude_code_endpoint = Some(cloud_anth.name.clone());

    // Export strips Local & Lan endpoints and their key references.
    let exported = PortableProfile::from_profile(&p, PublicExit::None, true, false);
    assert_eq!(exported.endpoints.len(), 1);
    assert_eq!(exported.endpoints[0].name, cloud_anth.name);
    assert_eq!(exported.endpoint_keys, BTreeSet::from([cloud_anth.name.clone()]));
    assert_eq!(exported.claude_code_endpoint, Some(cloud_anth.name.clone()));

    // Untrusted import payload with Local/Lan endpoints injected directly is stripped too.
    let mut forged = exported;
    forged.endpoints.push(local_ollama.clone());
    forged.endpoints.push(lan_llm.clone());
    forged.endpoint_keys.insert(local_ollama.name.clone());
    forged.endpoint_keys.insert(lan_llm.name.clone());
    forged.claude_code_endpoint = Some(local_ollama.name.clone());

    let mut secs = ProfileSecrets::default();
    let key = ApiKey::try_from("sk-endpoint-secret-123".to_owned()).unwrap();
    secs.endpoints.insert(cloud_anth.name.clone(), key.clone());
    secs.endpoints.insert(local_ollama.name.clone(), key.clone());
    secs.endpoints.insert(lan_llm.name.clone(), key);

    let (imported, kept) = forged
        .into_profile(
            Some(secs),
            ProfileId::try_from("ep-import").unwrap(),
            "EP Import".into(),
            None,
            sample_limits(),
            None,
        )
        .unwrap();
    assert_eq!(imported.endpoints, vec![cloud_anth.clone()]);
    assert_eq!(imported.endpoint_keys, BTreeSet::from([cloud_anth.name.clone()]));
    assert_eq!(imported.claude_code_endpoint, None);
    assert_eq!(kept.endpoints.len(), 1);
    assert!(kept.endpoints.contains_key(&cloud_anth.name));
}

#[test]
fn bundle_import_enforces_endpoint_uniqueness_and_max_limit() {
    use crate::{ENDPOINTS_MAX, EndpointKind};

    let p = sample_profile();
    let base = PortableProfile::from_profile(&p, PublicExit::None, false, false);

    // Duplicate internet endpoint names are rejected.
    let mut dup = base.clone();
    let e1 = make_endpoint("dup-ep", EndpointKind::OpenAi, "https://a.example.com/v1");
    let e2 = make_endpoint("dup-ep", EndpointKind::OpenAi, "https://b.example.com/v1");
    dup.endpoints = vec![e1, e2];
    assert_eq!(
        dup.into_profile(
            None,
            ProfileId::try_from("dup-import").unwrap(),
            "Dup".into(),
            None,
            sample_limits(),
            None,
        )
        .unwrap_err(),
        BundleError::InvalidFormat
    );

    // More than ENDPOINTS_MAX (32) internet endpoints are rejected with TooLarge.
    let mut overflow = base;
    overflow.endpoints = (0..=ENDPOINTS_MAX)
        .map(|i| {
            make_endpoint(
                &format!("ep-{i}"),
                EndpointKind::OpenAi,
                "https://api.example.com/v1",
            )
        })
        .collect();
    assert_eq!(
        overflow
            .into_profile(
                None,
                ProfileId::try_from("many-import").unwrap(),
                "Many".into(),
                None,
                sample_limits(),
                None,
            )
            .unwrap_err(),
        BundleError::TooLarge
    );
}

#[path = "bundle_accounts_tests.rs"]
mod accounts;
#[path = "bundle_ssh_tests.rs"]
mod ssh;
