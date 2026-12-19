use super::*;
use crate::fakes::{FakeHost, FakeImages, FakeRuntime, FakeStore, FakeVault};
use crate::profiles::ProfileService;
use rand::SeedableRng;
use rand::rngs::StdRng;

struct Static(Vec<ResolvedHostConfig>);
impl HostProviderDiscoverer for Static {
    fn discover(&self) -> PortResult<Vec<ResolvedHostConfig>> {
        Ok(self.0.clone())
    }
}

fn cfg(
    id: &str,
    harness: &str,
    dst: HostConfigDestination,
    kind: Option<EndpointKind>,
    url: Option<&str>,
) -> DiscoveredHostConfig {
    DiscoveredHostConfig {
        id: id.into(),
        source: harness.into(),
        harness: harness.into(),
        label: id.into(),
        destination: dst,
        kind,
        base_url: url.map(str::to_owned),
        models: vec![],
        has_api_key: true,
        hints: vec![],
    }
}

#[test]
#[allow(clippy::too_many_lines)]
fn taken_var_sets_endpoint_key_claude_auto_selects_and_bedrock_keeps_token() {
    let (store, runtime, vault) = (FakeStore::default(), FakeRuntime::default(), FakeVault::default());
    let p = ProfileService::new(&store, &FakeHost, &vault)
        .create("work", &mut StdRng::seed_from_u64(9))
        .unwrap();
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
    let existing = Endpoint::new(
        EndpointName::try_from("my-gw".to_owned()).unwrap(),
        EndpointKind::OpenAi,
        EndpointUrl::try_from("https://gw.example.com/v1".to_owned()).unwrap(),
        vec![],
    )
    .unwrap();
    ep_svc.add(&p.id, existing, None).unwrap();

    let items = vec![
        ResolvedHostConfig {
            preview: cfg(
                "opencode-cred:my-gw",
                "opencode",
                HostConfigDestination::SecretVariable,
                None,
                None,
            ),
            endpoint_name: None,
            provider: None,
            headers: vec![],
            api_key: None,
            secret_vars: vec![(
                SecretName::try_from("MY_GW_API_KEY".to_owned()).unwrap(),
                SecretValue::try_from("sk-gw-taken-123456".to_owned()).unwrap(),
            )],
        },
        ResolvedHostConfig {
            preview: cfg(
                "claude:custom",
                "claude-code",
                HostConfigDestination::OwnModel,
                Some(EndpointKind::Anthropic),
                Some("https://ant.example.com/v1"),
            ),
            endpoint_name: Some("claude-custom".into()),
            provider: None,
            headers: vec![],
            api_key: Some(ApiKey::try_from("sk-ant-custom-123456".to_owned()).unwrap()),
            secret_vars: vec![],
        },
        ResolvedHostConfig {
            preview: cfg(
                "claude:bedrock",
                "claude-code",
                HostConfigDestination::SecretVariable,
                None,
                None,
            ),
            endpoint_name: None,
            provider: None,
            headers: vec![],
            api_key: Some(ApiKey::try_from("sk-bedrock-token-123456".to_owned()).unwrap()),
            secret_vars: vec![(
                SecretName::try_from("CLAUDE_CODE_USE_BEDROCK".to_owned()).unwrap(),
                SecretValue::try_from("1".to_owned()).unwrap(),
            )],
        },
    ];
    let ids: Vec<String> = items.iter().map(|i| i.preview.id.clone()).collect();
    let out = import_host_configs(&ep_svc, &pr_svc, &Static(items), &p.id, &ids).unwrap();
    assert_eq!(
        out,
        ImportHostConfigsOutcome {
            imported: 3,
            skipped: 0
        }
    );
    let view = ep_svc.list(&p.id).unwrap();
    assert!(
        view.endpoints
            .iter()
            .find(|e| e.endpoint.name.as_str() == "my-gw")
            .unwrap()
            .has_key
    );
    assert_eq!(
        view.claude_code.as_ref().map(EndpointName::as_str),
        Some("claude-custom")
    );
    assert!(
        pr_svc
            .variables(&p.id)
            .unwrap()
            .iter()
            .any(|v| v.as_str() == "ANTHROPIC_AUTH_TOKEN")
    );
}
