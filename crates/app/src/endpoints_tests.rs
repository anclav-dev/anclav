use super::*;
use crate::fakes::{FakeDisks, FakeHost, FakeImages, FakeKeys, FakeRuntime, FakeStore, FakeVault};
use crate::machines::MachineService;
use crate::profiles::ProfileService;
use crate::providers::ProviderService;
use anclav_domain::{EndpointKind, EndpointUrl, PresetChange, SecretName, SecretValue};
use rand::SeedableRng;
use rand::rngs::StdRng;

const KEY: &str = "sk-endpoint-test-4242";

struct World {
    store: FakeStore,
    runtime: FakeRuntime,
    disks: FakeDisks,
    vault: FakeVault,
}

impl World {
    fn new() -> Self {
        let disks = FakeDisks::default();
        Self {
            runtime: FakeRuntime::on(&disks),
            store: FakeStore::default(),
            disks,
            vault: FakeVault::default(),
        }
    }
    fn endpoints(&self) -> EndpointService<'_, FakeStore, FakeImages, FakeRuntime, FakeVault> {
        EndpointService {
            store: &self.store,
            images: &FakeImages,
            runtime: &self.runtime,
            vault: &self.vault,
        }
    }
    fn profile(&self) -> ProfileId {
        let svc = ProfileService::new(&self.store, &FakeHost, &self.vault);
        let id = svc.create("Work", &mut StdRng::seed_from_u64(1)).unwrap().id;
        svc.set_exit(&id, &anclav_domain::Exit::System).unwrap();
        id
    }
    fn start(&self, id: &ProfileId) {
        MachineService {
            store: &self.store,
            images: &FakeImages,
            disks: &self.disks,
            keys: &FakeKeys,
            runtime: &self.runtime,
            vault: &self.vault,
            proxies: &crate::NoProxies,
            crypt: &crate::NoopLocalCrypt,
            idle: crate::IdlePolicy::default(),
        }
        .start(id)
        .unwrap();
    }
}

fn endpoint(name: &str, kind: EndpointKind, url: &str, models: &[&str]) -> Endpoint {
    Endpoint::new(
        name.to_owned().try_into().unwrap(),
        kind,
        EndpointUrl::try_from(url.to_owned()).unwrap(),
        models
            .iter()
            .map(|m| (*m).to_owned().try_into().unwrap())
            .collect(),
    )
    .unwrap()
}

fn key() -> ApiKey {
    ApiKey::try_from(KEY.to_owned()).unwrap()
}

#[test]
fn an_endpoint_is_kept_without_its_key_and_reaches_the_machines_sessions_and_harnesses() {
    let w = World::new();
    let id = w.profile();
    let svc = w.endpoints();
    let e = endpoint(
        "deep",
        EndpointKind::OpenAi,
        "https://api.deep.example/v1",
        &["chat"],
    );
    assert_eq!(svc.add(&id, e.clone(), Some(key())).unwrap(), Applied::NextStart);
    let stored = format!("{:?}", w.store.load(&id).unwrap().unwrap());
    assert!(
        stored.contains("api.deep.example") && !stored.contains(KEY),
        "{stored}"
    );
    assert!(svc.add(&id, e.clone(), None).is_err(), "one name once");

    w.start(&id);
    let run = w.runtime.plans().pop().unwrap();
    assert_eq!(run.guest.endpoints, std::slice::from_ref(&e));
    let names: Vec<&str> = run.guest.secrets.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["DEEP_API_KEY"]);

    // While it runs, a new endpoint and a forgotten key reach it at once.
    let lm = endpoint("lm", EndpointKind::Local, "http://127.0.0.1:1234/v1", &[]);
    assert_eq!(svc.add(&id, lm, None).unwrap(), Applied::Now);
    assert_eq!(w.runtime.endpoints.borrow().len(), 2);
    svc.set_key(&id, &e.name, None).unwrap();
    assert!(w.runtime.secrets.borrow().is_empty());
    let view = svc.list(&id).unwrap();
    assert!(view.endpoints.iter().all(|v| !v.has_key));
    svc.remove(&id, &e.name).unwrap();
    assert_eq!(w.runtime.endpoints.borrow().len(), 1);
}

#[test]
fn a_blocked_host_is_told_on_its_row() {
    let w = World::new();
    let id = w.profile();
    let profiles = ProfileService::new(&w.store, &FakeHost, &w.vault);
    let host = anclav_domain::BlockedHost::listed("deep.example").unwrap();
    profiles
        .change_presets(&id, &[PresetChange::Block { host }])
        .unwrap();
    let svc = w.endpoints();
    svc.add(
        &id,
        endpoint("deep", EndpointKind::OpenAi, "https://api.deep.example/v1", &[]),
        None,
    )
    .unwrap();
    assert_eq!(svc.list(&id).unwrap().endpoints[0].blocked, Some(BlockedBy::List));
}

#[test]
fn claude_code_on_an_endpoint_is_relinked_and_the_endpoint_stays_while_it_is_used() {
    let w = World::new();
    let id = w.profile();
    let svc = w.endpoints();
    let anth = endpoint(
        "kimi",
        EndpointKind::Anthropic,
        "https://api.kimi.example/anthropic",
        &["k2"],
    );
    let open = endpoint("deep", EndpointKind::OpenAi, "https://api.deep.example/v1", &[]);
    svc.add(&id, anth.clone(), Some(key())).unwrap();
    svc.add(&id, open.clone(), None).unwrap();
    let h = svc.harnesses();
    assert!(matches!(
        h.set_claude_code_endpoint(&id, Some(open.name.clone())),
        Err(AppError::Endpoint(EndpointError::NotAnthropic(_)))
    ));
    w.start(&id);
    h.install(&id, Harness::ClaudeCode).unwrap();
    h.set_claude_code_endpoint(&id, Some(anth.name.clone())).unwrap();
    let launcher = w.runtime.launchers.borrow()[0].clone();
    assert!(launcher.contains("unset ANTHROPIC_API_KEY"), "{launcher}");
    assert!(
        launcher.contains("ANTHROPIC_AUTH_TOKEN=\"$KIMI_API_KEY\""),
        "{launcher}"
    );
    assert!(!launcher.contains(KEY));
    assert!(matches!(
        svc.remove(&id, &anth.name),
        Err(AppError::EndpointInUse(_))
    ));

    // Its models name the launcher's model: relinked with them.
    svc.set_models(&id, &anth.name, &["k3".to_owned().try_into().unwrap()])
        .unwrap();
    assert!(w.runtime.launchers.borrow()[0].contains("ANTHROPIC_MODEL='k3'"));
    h.set_claude_code_endpoint(&id, None).unwrap();
    assert!(
        w.runtime
            .launchers
            .borrow()
            .iter()
            .all(|l| !l.contains("ANTHROPIC_BASE_URL"))
    );
    svc.remove(&id, &anth.name).unwrap();
}

#[test]
fn a_model_list_is_fetched_by_the_running_machine_with_the_kept_key() {
    let w = World::new();
    let id = w.profile();
    let svc = w.endpoints();
    let e = endpoint("deep", EndpointKind::OpenAi, "https://api.deep.example/v1", &[]);
    svc.add(&id, e.clone(), Some(key())).unwrap();
    assert!(matches!(
        svc.fetch_kept(&id, &e.name),
        Err(AppError::NotRunning(_))
    ));
    w.start(&id);
    *w.runtime.models.borrow_mut() = vec!["chat".to_owned().try_into().unwrap()];
    assert_eq!(svc.fetch_kept(&id, &e.name).unwrap().len(), 1);
    assert!(
        w.runtime
            .calls
            .borrow()
            .iter()
            .any(|c| c.ends_with(&format!("key {KEY}")))
    );
}

#[test]
fn own_variables_are_kept_by_name_and_never_a_keys_name() {
    let w = World::new();
    let id = w.profile();
    let providers = ProviderService {
        store: &w.store,
        runtime: &w.runtime,
        vault: &w.vault,
    };
    let name = |s: &str| SecretName::try_from(s.to_owned()).unwrap();
    let value = SecretValue::try_from("hf_secret+value=".to_owned()).unwrap();
    providers
        .set_variable(&id, name("HF_TOKEN"), value.clone())
        .unwrap();
    assert!(matches!(
        providers.set_variable(&id, name("OPENAI_API_KEY"), value.clone()),
        Err(AppError::Variable(_))
    ));
    let stored = format!("{:?}", w.store.load(&id).unwrap().unwrap());
    assert!(
        stored.contains("HF_TOKEN") && !stored.contains("hf_secret"),
        "{stored}"
    );
    w.start(&id);
    let run = w.runtime.plans().pop().unwrap();
    assert_eq!(run.guest.secrets[0].name, "HF_TOKEN");
    providers.remove_variable(&id, &name("HF_TOKEN")).unwrap();
    assert!(providers.variables(&id).unwrap().is_empty());
}
