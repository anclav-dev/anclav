use anclav_domain::{AccountAnswer, Credential, SlotName};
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
    /// A running profile with Codex installed and signed in to.
    fn new() -> (Self, ProfileId) {
        let disks = FakeDisks::default();
        let w = Self {
            runtime: FakeRuntime::on(&disks),
            store: FakeStore::default(),
            disks,
            vault: FakeVault::default(),
        };
        let svc = ProfileService::new(&w.store, &FakeHost, &w.vault);
        let id = svc.create("Work", &mut StdRng::seed_from_u64(1)).unwrap().id;
        svc.set_exit(&id, &anclav_domain::Exit::System).unwrap();
        let machines = MachineService {
            store: &w.store,
            images: &FakeImages,
            disks: &w.disks,
            keys: &FakeKeys,
            runtime: &w.runtime,
            vault: &w.vault,
            proxies: &crate::NoProxies,
            crypt: &crate::NoopLocalCrypt,
            idle: crate::IdlePolicy::default(),
        };
        machines.start(&id).unwrap();
        let h = w.harnesses();
        h.install(&id, Harness::Codex).unwrap();
        h.set_credential(&id, Harness::Codex, Credential::SignIn).unwrap();
        (w, id)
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
    fn asked(&self) -> Vec<AccountAsk> {
        std::mem::take(&mut self.runtime.accounts.borrow_mut().asked)
    }
    fn kept(&self, id: &ProfileId) -> Option<AccountSet> {
        load(&self.store, id)
            .unwrap()
            .accounts
            .get(&Harness::Codex)
            .cloned()
    }
}

fn name(s: &str) -> SlotName {
    SlotName::try_from(s.to_owned()).unwrap()
}

fn settle(slots: &[u8], active: u8) -> AccountAsk {
    settle_removing(slots, active, &[])
}

fn settle_removing(slots: &[u8], active: u8, remove: &[u8]) -> AccountAsk {
    let ids = |ns: &[u8]| ns.iter().map(|n| SlotId::try_from(*n).unwrap()).collect();
    AccountAsk::Settle {
        sets: vec![SettledSet {
            harness: Harness::Codex,
            slots: ids(slots),
            active: SlotId::try_from(active).unwrap(),
            remove: ids(remove),
        }],
        forget: false,
    }
}

#[test]
fn a_second_account_keeps_the_first_and_the_machine_hears_numbers_only() {
    let (w, id) = World::new();
    let h = w.harnesses();
    let set = h
        .add_account(&id, Harness::Codex, name("Personal"), name("Work"))
        .unwrap();
    assert_eq!(set.active().get(), 2);
    assert_eq!(w.asked(), [settle(&[1, 2], 2)]);
    let launcher = w.runtime.launchers.borrow().join("");
    assert!(
        launcher.contains("CODEX_HOME"),
        "relinked to read the pointer: {launcher}"
    );
    assert_eq!(w.kept(&id), Some(set.clone()));
    let wire = format!("{:?}", settle(&[1, 2], 2));
    assert!(!wire.contains("Work"));
    let third = h
        .add_account(&id, Harness::Codex, name("ignored"), name("Clients"))
        .unwrap();
    assert_eq!(third.slots().len(), 3);
    assert!(matches!(
        h.add_account(&id, Harness::Codex, name("x"), name("More")),
        Err(AppError::Accounts(AccountsRefusal::Set(AccountSetError::Full)))
    ));
}

#[test]
fn a_switch_or_a_rename_is_kept_only_once_the_machine_did_it() {
    let (w, id) = World::new();
    let h = w.harnesses();
    h.add_account(&id, Harness::Codex, name("A"), name("B")).unwrap();
    w.asked();
    let set = h.switch_account(&id, Harness::Codex, SlotId::FIRST).unwrap();
    assert_eq!(set.active(), SlotId::FIRST);
    assert_eq!(w.asked(), [settle(&[1, 2], 1)]);
    let renamed = h
        .rename_account(&id, Harness::Codex, SlotId::FIRST, name("Home"))
        .unwrap();
    assert_eq!(renamed.slots()[0].name.as_str(), "Home");
    assert!(w.asked().is_empty(), "a name never reaches the machine");
    assert!(
        h.switch_account(&id, Harness::Codex, SlotId::try_from(9).unwrap())
            .is_err()
    );
}

#[test]
fn signing_out_of_one_account_waits_for_the_tool_and_puts_the_next_in_use() {
    let (w, id) = World::new();
    let h = w.harnesses();
    h.add_account(&id, Harness::Codex, name("A"), name("B")).unwrap();
    h.add_account(&id, Harness::Codex, name("A"), name("C")).unwrap();
    w.asked();
    w.runtime.accounts.borrow_mut().running = Some(Harness::Codex);
    assert!(matches!(
        h.leave_account(&id, Harness::Codex),
        Err(AppError::Accounts(AccountsRefusal::InUse("Codex CLI")))
    ));
    assert_eq!(w.kept(&id).unwrap().slots().len(), 3, "nothing changed");
    w.runtime.accounts.borrow_mut().running = None;
    w.asked();
    // C (account 3) in use: its folder goes, nothing of the first is touched.
    let next = h.leave_account(&id, Harness::Codex).unwrap().unwrap();
    assert_eq!(next.active(), SlotId::FIRST);
    assert_eq!(
        w.asked(),
        [settle_removing(&[1, 2], 1, &[3])],
        "only C's folder is named"
    );
    // The first in use: only signed out of, then B is in use.
    let left = h.leave_account(&id, Harness::Codex).unwrap().unwrap();
    assert_eq!(left.active().get(), 2);
    assert_eq!(
        w.asked(),
        [
            AccountAsk::SignOut {
                harness: Harness::Codex,
                slot: Some(SlotId::FIRST)
            },
            settle(&[2], 2)
        ]
    );
    assert_eq!(h.leave_account(&id, Harness::Codex).unwrap(), None);
    assert_eq!(w.kept(&id), None);
}

#[test]
fn signing_out_of_all_removes_the_folders_then_the_first_sign_in() {
    let (w, id) = World::new();
    let h = w.harnesses();
    h.add_account(&id, Harness::Codex, name("A"), name("B")).unwrap();
    w.asked();
    h.leave_all_accounts(&id, Harness::Codex).unwrap();
    assert_eq!(
        w.asked(),
        [
            AccountAsk::Settle {
                sets: vec![SettledSet::none(Harness::Codex)],
                forget: true
            },
            AccountAsk::SignOut {
                harness: Harness::Codex,
                slot: Some(SlotId::FIRST)
            }
        ]
    );
    assert_eq!(w.kept(&id), None);
}

#[test]
fn accounts_apart_are_refused_where_they_cannot_be() {
    let (w, id) = World::new();
    let h = w.harnesses();
    assert!(matches!(
        h.add_account(&id, Harness::Cursor, name("A"), name("B")),
        Err(AppError::NotInstalled("Cursor agent", _))
    ));
    h.set_credential(&id, Harness::Codex, Credential::Key).unwrap();
    assert!(matches!(
        h.add_account(&id, Harness::Codex, name("A"), name("B")),
        Err(AppError::Accounts(AccountsRefusal::UsesKey(_)))
    ));
    assert!(w.asked().is_empty());
    let answer = refused(&AccountAnswer::Settled, "x");
    assert!(matches!(answer, AppError::Adapter { .. }));
}

#[test]
fn every_account_can_go_after_a_switch_to_a_key() {
    let (w, id) = World::new();
    let h = w.harnesses();
    h.add_account(&id, Harness::Codex, name("A"), name("B")).unwrap();
    h.set_credential(&id, Harness::Codex, Credential::Key).unwrap();
    w.asked();
    h.leave_all_accounts(&id, Harness::Codex).unwrap();
    assert_eq!(w.kept(&id), None, "no folder of a key's harness is left behind");
    assert!(matches!(w.asked()[0], AccountAsk::Settle { forget: true, .. }));
}

#[test]
fn a_copy_forgets_the_accounts_it_did_not_take_once_and_only_when_the_machine_did() {
    let (w, id) = World::new();
    let h = w.harnesses();
    update(&w.store, &id, |p| {
        p.forget_other_accounts = true;
        Ok(())
    })
    .unwrap();
    w.runtime.accounts.borrow_mut().running = Some(Harness::ClaudeCode);
    assert!(
        h.accounts(&id).is_err(),
        "refused: the flag stays for the next try"
    );
    assert!(load(&w.store, &id).unwrap().forget_other_accounts);
    w.runtime.accounts.borrow_mut().running = None;
    w.asked();
    h.accounts(&id).unwrap();
    let asked = w.asked();
    let AccountAsk::Settle { sets, forget: true } = &asked[0] else {
        unreachable!("the copy's settle first: {asked:?}");
    };
    assert!(sets.iter().all(|s| s.slots.is_empty()) && sets.len() == Harness::ALL.len());
    assert!(!load(&w.store, &id).unwrap().forget_other_accounts);
    h.accounts(&id).unwrap();
    assert!(matches!(w.asked()[..], [AccountAsk::Read { .. }]), "once");
}

#[test]
fn a_profile_variable_that_moves_the_tool_s_folder_refuses_another_account() {
    let (w, id) = World::new();
    let h = w.harnesses();
    h.install(&id, Harness::Cursor).unwrap();
    h.install(&id, Harness::OpenCode).unwrap();
    h.set_credential(&id, Harness::OpenCode, Credential::SignIn)
        .unwrap();
    update(&w.store, &id, |p| {
        for var in ["CODEX_HOME", "CURSOR_CONFIG_DIR", "OPENCODE_DB"] {
            p.variables
                .insert(anclav_domain::SecretName::try_from(var.to_owned()).unwrap());
        }
        Ok(())
    })
    .unwrap();
    for harness in [Harness::Codex, Harness::Cursor, Harness::OpenCode] {
        assert!(
            matches!(
                h.add_account(&id, harness, name("A"), name("B")),
                Err(AppError::Accounts(AccountsRefusal::OwnFolder(_)))
            ),
            "{harness:?}"
        );
    }
    assert!(w.asked().is_empty());
}

#[test]
fn adding_an_account_on_a_copy_finishes_its_cleanup_first() {
    let (w, id) = World::new();
    update(&w.store, &id, |p| {
        p.forget_other_accounts = true;
        Ok(())
    })
    .unwrap();
    w.asked();
    w.harnesses()
        .add_account(&id, Harness::Codex, name("A"), name("B"))
        .unwrap();
    let asked = w.asked();
    assert!(
        matches!(&asked[0], AccountAsk::Settle { forget: true, .. }),
        "{asked:?}"
    );
    assert!(!load(&w.store, &id).unwrap().forget_other_accounts);
}
