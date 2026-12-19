use super::*;
use crate::fakes::{FakeHost, FakeImages, FakeRuntime, FakeStore, FakeVault};
use crate::profiles::ProfileService;
use rand::SeedableRng;
use rand::rngs::StdRng;

struct StaticDiscoverer(Vec<ResolvedHostConfig>);
impl HostProviderDiscoverer for StaticDiscoverer {
    fn discover(&self) -> PortResult<Vec<ResolvedHostConfig>> {
        Ok(self.0.clone())
    }
}

#[test]
fn preview_redacts_keys_and_import_copies_only_selected_into_chosen_profile() {
    let store = FakeStore::default();
    let runtime = FakeRuntime::default();
    let vault = FakeVault::default();
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let p = profiles.create("work", &mut StdRng::seed_from_u64(1)).unwrap();

    let key = ApiKey::try_from("sk-secret-value-123456".to_owned()).unwrap();
    let resolved = vec![
        ResolvedHostConfig {
            preview: DiscoveredHostConfig {
                id: "opencode:deepseek".into(),
                source: "opencode".into(),
                harness: "opencode".into(),
                label: "DeepSeek".into(),
                destination: HostConfigDestination::OwnModel,
                kind: Some(EndpointKind::OpenAi),
                base_url: Some("https://api.deepseek.com/v1".into()),
                models: vec!["deepseek-chat".into()],
                has_api_key: true,
                hints: vec![],
            },
            endpoint_name: Some("deepseek".into()),
            provider: None,
            headers: vec![],
            api_key: Some(key),
            secret_vars: vec![],
        },
        ResolvedHostConfig {
            preview: DiscoveredHostConfig {
                id: "claude:bedrock".into(),
                source: "claude".into(),
                harness: "claude-code".into(),
                label: "Claude (Bedrock)".into(),
                destination: HostConfigDestination::SecretVariable,
                kind: None,
                base_url: None,
                models: vec![],
                has_api_key: false,
                hints: vec!["Bedrock".into()],
            },
            endpoint_name: None,
            provider: None,
            headers: vec![],
            api_key: None,
            secret_vars: vec![(
                SecretName::try_from("CLAUDE_CODE_USE_BEDROCK".to_owned()).unwrap(),
                SecretValue::try_from("1".to_owned()).unwrap(),
            )],
        },
    ];

    // Debug output never contains the raw secret.
    let dbg = format!("{resolved:?}");
    assert!(!dbg.contains("sk-secret-value"));

    let discoverer = StaticDiscoverer(resolved);
    let preview = preview_host_configs(&discoverer).unwrap();
    assert_eq!(preview.len(), 2);
    assert!(preview[0].has_api_key);

    let ep_svc = EndpointService {
        store: &store,
        images: &FakeImages,
        runtime: &runtime,
        vault: &vault,
    };
    let pr_svc = ProviderService {
        store: &store,
        runtime: &runtime,
        vault: &vault,
    };

    // Import ONLY the first item.
    let outcome = import_host_configs(
        &ep_svc,
        &pr_svc,
        &discoverer,
        &p.id,
        &["opencode:deepseek".to_owned()],
    )
    .unwrap();
    assert_eq!(
        outcome,
        ImportHostConfigsOutcome {
            imported: 1,
            skipped: 0
        }
    );

    let view = ep_svc.list(&p.id).unwrap();
    assert_eq!(view.endpoints.len(), 1);
    assert_eq!(view.endpoints[0].endpoint.name.as_str(), "deepseek");
    assert!(view.endpoints[0].has_key);
    // Unselected Bedrock var was NOT imported.
    assert!(pr_svc.variables(&p.id).unwrap().is_empty());
}

#[test]
fn unique_endpoint_name_avoids_reserved_and_existing_names() {
    let mut existing = BTreeSet::new();
    let n1 = unique_endpoint_name("openai", &existing).unwrap();
    assert_eq!(n1.as_str(), "openai-custom");
    existing.insert("deepseek".into());
    let n2 = unique_endpoint_name("DeepSeek", &existing).unwrap();
    assert_eq!(n2.as_str(), "deepseek-custom");
}

#[test]
fn import_stores_builtin_provider_and_env_var_credentials() {
    let store = FakeStore::default();
    let runtime = FakeRuntime::default();
    let vault = FakeVault::default();
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let p = profiles.create("agents", &mut StdRng::seed_from_u64(7)).unwrap();

    let resolved = vec![
        ResolvedHostConfig {
            preview: DiscoveredHostConfig {
                id: "opencode-cred:openai".into(),
                source: "OpenCode (opencode.db)".into(),
                harness: "opencode".into(),
                label: "OpenAI".into(),
                destination: HostConfigDestination::ProviderKey,
                kind: None,
                base_url: None,
                models: vec![],
                has_api_key: true,
                hints: vec!["OPENAI_API_KEY".into()],
            },
            endpoint_name: None,
            provider: Some(Provider::OpenAi),
            headers: vec![],
            api_key: Some(ApiKey::try_from("sk-openai-secret-123456".to_owned()).unwrap()),
            secret_vars: vec![],
        },
        ResolvedHostConfig {
            preview: DiscoveredHostConfig {
                id: "opencode-cred:nearai".into(),
                source: "OpenCode (opencode.db)".into(),
                harness: "opencode".into(),
                label: "NEAR AI Cloud".into(),
                destination: HostConfigDestination::SecretVariable,
                kind: None,
                base_url: Some("https://cloud-api.near.ai/v1".into()),
                models: vec!["deepseek-ai/DeepSeek-V4.1-Flash-1017-abliterated".into()],
                has_api_key: true,
                hints: vec!["NEARAI_API_KEY".into()],
            },
            endpoint_name: None,
            provider: None,
            headers: vec![],
            api_key: None,
            secret_vars: vec![(
                SecretName::try_from("NEARAI_API_KEY".to_owned()).unwrap(),
                SecretValue::try_from("sk-nearai-secret-789012".to_owned()).unwrap(),
            )],
        },
    ];

    let discoverer = StaticDiscoverer(resolved);
    let ep_svc = EndpointService {
        store: &store,
        images: &FakeImages,
        runtime: &runtime,
        vault: &vault,
    };
    let pr_svc = ProviderService {
        store: &store,
        runtime: &runtime,
        vault: &vault,
    };

    let outcome = import_host_configs(
        &ep_svc,
        &pr_svc,
        &discoverer,
        &p.id,
        &["opencode-cred:openai".into(), "opencode-cred:nearai".into()],
    )
    .unwrap();
    assert_eq!(
        outcome,
        ImportHostConfigsOutcome {
            imported: 2,
            skipped: 0
        }
    );
    assert!(ep_svc.list(&p.id).unwrap().endpoints.is_empty());
    let providers = pr_svc.list(&p.id).unwrap();
    assert!(providers.contains(&(Provider::OpenAi, true)));
    let vars = pr_svc.variables(&p.id).unwrap();
    assert_eq!(vars.len(), 1);
    assert_eq!(vars[0].as_str(), "NEARAI_API_KEY");
}

#[test]
fn matches_harness_filters_by_canonical_harness_id() {
    let preview = DiscoveredHostConfig {
        id: "cursor:api-key".into(),
        source: "cli-config.json".into(),
        harness: "cursor".into(),
        label: "Cursor API key".into(),
        destination: HostConfigDestination::SecretVariable,
        kind: None,
        base_url: None,
        models: vec![],
        has_api_key: true,
        hints: vec!["CURSOR_API_KEY".into()],
    };
    assert!(preview.matches_harness(None));
    assert!(preview.matches_harness(Some("")));
    assert!(preview.matches_harness(Some("   ")));
    assert!(preview.matches_harness(Some("cursor")));
    assert!(preview.matches_harness(Some(" cursor ")));
    assert!(!preview.matches_harness(Some("opencode")));
    assert!(!preview.matches_harness(Some("copilot")));
}
