use anclav_domain::AccountText;
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::fakes::{FakeDisks, FakeHost, FakeImages, FakeKeys, FakeRuntime, FakeStore, FakeVault};
use crate::machines::MachineService;
use crate::profiles::ProfileService;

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
    fn harnesses(&self) -> HarnessService<'_, FakeStore, FakeImages, FakeRuntime> {
        HarnessService {
            store: &self.store,
            images: &FakeImages,
            runtime: &self.runtime,
            cache: None,
            downloader: None,
        }
    }
    fn profile(&self) -> ProfileId {
        let svc = ProfileService::new(&self.store, &FakeHost, &self.vault);
        svc.create("Work", &mut StdRng::seed_from_u64(1)).unwrap().id
    }
    fn start(&self, id: &ProfileId) {
        let machines = MachineService {
            store: &self.store,
            images: &FakeImages,
            disks: &self.disks,
            keys: &FakeKeys,
            runtime: &self.runtime,
            vault: &self.vault,
            proxies: &crate::NoProxies,
            crypt: &crate::NoopLocalCrypt,
            idle: crate::IdlePolicy::default(),
        };
        machines.start(id).unwrap();
    }
}

fn account(harness: Harness, who: Option<&str>) -> Account {
    Account {
        harness,
        who: who.and_then(AccountText::fit),
        plan: None,
    }
}

#[test]
fn accounts_are_asked_of_the_running_machine_for_the_harnesses_it_can_tell() {
    let w = World::new();
    let id = w.profile();
    let h = w.harnesses();
    assert!(matches!(h.accounts(&id), Err(AppError::NotRunning(_))));
    assert!(
        w.runtime.accounts.borrow().asked.is_empty(),
        "a stopped machine is not asked"
    );
    w.start(&id);
    w.runtime.accounts.borrow_mut().signed_in = vec![
        account(Harness::Codex, Some("chris@example.com")),
        account(Harness::ClaudeCode, None),
        account(Harness::Codex, Some("again")),
        account(Harness::Antigravity, Some("not asked for")),
    ];
    let found = h.accounts(&id).unwrap();
    let ids: Vec<Harness> = found.iter().map(|a| a.harness).collect();
    assert_eq!(
        ids,
        [Harness::ClaudeCode, Harness::Codex],
        "the catalog's order, each once, only those asked"
    );
    assert_eq!(found[1].who.as_ref().unwrap().as_str(), "chris@example.com");
    let AccountAsk::Read { harnesses } = &w.runtime.accounts.borrow().asked[0] else {
        unreachable!("a read");
    };
    assert!(harnesses.contains(&Harness::Copilot) && !harnesses.contains(&Harness::Antigravity));
}

#[test]
fn a_sign_out_is_done_in_the_machine_for_a_harness_with_a_known_sign_in() {
    let w = World::new();
    let id = w.profile();
    let h = w.harnesses();
    assert!(matches!(
        h.sign_out(&id, Harness::Codex),
        Err(AppError::NotRunning(_))
    ));
    w.start(&id);
    w.runtime.accounts.borrow_mut().signed_in = vec![account(Harness::Codex, Some("me"))];
    h.sign_out(&id, Harness::Codex).unwrap();
    assert!(h.accounts(&id).unwrap().is_empty());
    assert!(
        h.sign_out(&id, Harness::Antigravity).is_err(),
        "nothing known to forget"
    );
    let asked = &w.runtime.accounts.borrow().asked;
    assert_eq!(
        asked[0],
        AccountAsk::SignOut {
            harness: Harness::Codex
        }
    );
    assert_eq!(asked.len(), 2, "Antigravity's sign-out never reached the machine");
}
