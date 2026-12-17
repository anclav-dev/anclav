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
            default_entry: None,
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
        account(Harness::Antigravity, None),
    ];
    w.runtime.accounts.borrow_mut().unreadable = vec![Harness::OpenCode, Harness::Codex, Harness::OpenCode];
    let read = h.accounts(&id).unwrap();
    let ids: Vec<Harness> = read.accounts.iter().map(|a| a.harness).collect();
    assert_eq!(
        ids,
        [Harness::ClaudeCode, Harness::Codex, Harness::Antigravity],
        "the catalog's order, each once"
    );
    assert_eq!(
        read.accounts[1].who.as_ref().unwrap().as_str(),
        "chris@example.com"
    );
    assert_eq!(
        read.unreadable,
        [Harness::OpenCode],
        "deduplicated, ordered, and excludes signed-in harnesses"
    );
    let AccountAsk::Read { harnesses } = &w.runtime.accounts.borrow().asked[0] else {
        unreachable!("a read");
    };
    assert_eq!(
        harnesses,
        &Harness::ALL,
        "every harness says where it keeps its sign-in"
    );
}

#[test]
fn a_sign_out_is_done_in_the_machine() {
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
    assert!(h.accounts(&id).unwrap().accounts.is_empty());
    h.sign_out(&id, Harness::Antigravity).unwrap();
    let asked = &w.runtime.accounts.borrow().asked;
    assert_eq!(
        asked[0],
        AccountAsk::SignOut {
            harness: Harness::Codex,
            slot: None
        }
    );
    assert_eq!(
        asked[2],
        AccountAsk::SignOut {
            harness: Harness::Antigravity,
            slot: None
        },
        "Antigravity's sign-in is forgotten in the machine too"
    );
}
