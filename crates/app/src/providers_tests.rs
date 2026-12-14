use super::*;
use crate::fakes::{FakeDisks, FakeHost, FakeImages, FakeKeys, FakeRuntime, FakeStore, FakeVault};
use crate::machines::MachineService;
use crate::profiles::ProfileService;
use anclav_domain::{Exit, ProfileId};
use rand::SeedableRng;
use rand::rngs::StdRng;
use std::rc::Rc;

fn key(s: &str) -> ApiKey {
    ApiKey::try_from(s.to_owned()).unwrap()
}

#[test]
fn keys_go_to_the_vault_with_the_exit_and_to_a_running_machine() {
    let (store, vault, disks) = (FakeStore::default(), FakeVault::default(), FakeDisks::default());
    let runtime = FakeRuntime::on(&disks);
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let p = profiles.create("Work", &mut StdRng::seed_from_u64(1)).unwrap();
    let exit: Exit = "http://u:pw@proxy.example:3128".parse().unwrap();
    profiles.set_exit(&p.id, &exit).unwrap();
    let svc = ProviderService {
        store: &store,
        runtime: &runtime,
        vault: &vault,
    };
    let applied = svc
        .set(&p.id, Provider::Anthropic, key("sk-ant-test-1234"))
        .unwrap();
    assert_eq!(applied, Applied::NextStart);
    // The exit's secrets stay; setting the exit again keeps the key.
    profiles.set_exit(&p.id, &exit).unwrap();
    let kept = vault.get(p.vault_id.as_ref().unwrap()).unwrap();
    assert_eq!(kept.exit.proxy_password.as_deref(), Some("pw"));
    assert!(kept.providers.contains_key(&Provider::Anthropic));
    let listed = svc.list(&p.id).unwrap();
    assert!(listed.contains(&(Provider::Anthropic, true)));
    assert!(listed.contains(&(Provider::OpenAi, false)));

    // A start gives the run boot the keys, never the provisioning boot.
    let machines = MachineService {
        store: &store,
        images: &FakeImages,
        disks: &disks,
        keys: &FakeKeys,
        runtime: &runtime,
        vault: &vault,
        proxies: &crate::NoProxies,
        crypt: &crate::NoopLocalCrypt,
        idle: crate::IdlePolicy::default(),
    };
    machines.start(&p.id).unwrap();
    let plans = runtime.plans();
    assert!(plans[0].guest.secrets.is_empty());
    let names: Vec<&str> = plans[1].guest.secrets.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["ANTHROPIC_API_KEY"]);

    // While it runs, its sessions get a change at once.
    let applied = svc.set(&p.id, Provider::Xai, key("xai-test-12345678")).unwrap();
    assert_eq!(applied, Applied::Now);
    assert_eq!(runtime.secrets.borrow().len(), 2);
    svc.remove(&p.id, Provider::Anthropic).unwrap();
    let names: Vec<String> = runtime.secrets.borrow().iter().map(|s| s.name.clone()).collect();
    assert_eq!(names, ["XAI_API_KEY"]);
    assert_eq!(
        store.load(&p.id).unwrap().unwrap().providers,
        [Provider::Xai].into()
    );
}

/// One profile's world, shared with what other threads do meanwhile.
struct World {
    store: FakeStore,
    disks: FakeDisks,
    runtime: FakeRuntime,
    vault: FakeVault,
}

impl World {
    fn new() -> (Rc<Self>, ProfileId) {
        let disks = FakeDisks::default();
        let w = Rc::new(Self {
            store: FakeStore::default(),
            runtime: FakeRuntime::on(&disks),
            disks,
            vault: FakeVault::default(),
        });
        let p = ProfileService::new(&w.store, &FakeHost, &w.vault)
            .create("Work", &mut StdRng::seed_from_u64(1))
            .unwrap();
        (w, p.id)
    }
    fn providers(&self) -> ProviderService<'_, FakeStore, FakeRuntime, FakeVault> {
        ProviderService {
            store: &self.store,
            runtime: &self.runtime,
            vault: &self.vault,
        }
    }
    fn machines(
        &self,
    ) -> MachineService<
        '_,
        FakeStore,
        FakeImages,
        FakeDisks,
        FakeKeys,
        FakeRuntime,
        FakeVault,
        crate::NoProxies,
    > {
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
    }
}

#[test]
fn a_key_removed_while_the_device_is_applied_never_reaches_the_machine() {
    let (w, id) = World::new();
    w.providers()
        .set(&id, Provider::Anthropic, key("sk-ant-test-1234"))
        .unwrap();
    let other = Rc::clone(&w);
    let removed = id.clone();
    w.runtime.while_provisioning.push(move || {
        other.providers().remove(&removed, Provider::Anthropic).unwrap();
    });
    w.machines().start(&id).unwrap();
    let plans = w.runtime.plans();
    assert_eq!(plans.len(), 2, "provisioned, then booted");
    assert!(
        plans[1].guest.secrets.is_empty(),
        "the run boot read the keys again"
    );
}

#[test]
fn a_key_removed_while_another_is_given_never_comes_back_to_the_machine() {
    let (w, id) = World::new();
    let p = w.store.load(&id).unwrap().unwrap();
    w.runtime.set_ready(&p.id);
    // Another thread removes the key as soon as it gets the lock this change holds.
    let (other, id) = (Rc::clone(&w), p.id.clone());
    w.store.waiting.push(move || {
        other.providers().remove(&id, Provider::Anthropic).unwrap();
    });
    w.providers()
        .set(&p.id, Provider::Anthropic, key("sk-ant-test-1234"))
        .unwrap();
    assert!(
        w.runtime.secrets.borrow().is_empty(),
        "the removal reached the machine last"
    );
    assert!(w.store.load(&p.id).unwrap().unwrap().providers.is_empty());
}
