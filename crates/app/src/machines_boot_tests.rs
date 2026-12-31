//! Regression tests for applying `pending-data.tar.gz` inside `MachineService::start_with_user_data`
//! strictly under `machine_lock`, before `forget_other_accounts` and `reconcile_on_boot`.

use std::cell::RefCell;

use anclav_domain::{
    AccountAsk, EntryRoute, Harness, HarnessPermissions, PermissionMode, ProfileId,
};
use rand::SeedableRng;
use rand::rngs::StdRng;

use crate::boot::IdlePolicy;
use crate::entry::NoEntryTunnel;
use crate::error::AppError;
use crate::fakes::{FakeDisks, FakeHost, FakeImages, FakeKeys, FakeRuntime, FakeStore, FakeVault};
use crate::machines::{LogPolicy, MachineService, StartOutcome};
use crate::ports::{MachineRuntime, ProfileStore, RuntimeStatus};
use crate::profiles::ProfileService;

struct BootWorld {
    store: FakeStore,
    disks: FakeDisks,
    runtime: FakeRuntime,
    vault: FakeVault,
}

impl BootWorld {
    fn new() -> Self {
        let disks = FakeDisks::default();
        let runtime = FakeRuntime::on(&disks);
        Self {
            store: FakeStore::default(),
            disks,
            runtime,
            vault: FakeVault::default(),
        }
    }

    fn svc(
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
            idle: IdlePolicy::default(),
        }
    }
}

#[test]
fn pending_user_data_applies_under_machine_lock_before_forget_other_accounts_and_reconcile() {
    let w = BootWorld::new();
    let profiles = ProfileService::new(&w.store, &FakeHost, &w.vault);
    let mut p = profiles
        .create("Imported", &mut StdRng::seed_from_u64(42))
        .unwrap();
    p.forget_other_accounts = true;
    p.harnesses.insert(Harness::ClaudeCode, "2.1.300".into());
    w.store.save(&p).unwrap();
    let mut perms = HarnessPermissions::default();
    perms.set(Harness::ClaudeCode, PermissionMode::FullAccess);
    w.store.set_harness_permissions(&p.id, &perms).unwrap();

    let events = RefCell::new(Vec::<&'static str>::new());
    let apply = |pid: &ProfileId| -> Result<bool, AppError> {
        assert_eq!(pid, &p.id);
        assert!(w.store.machine.held(), "must hold machine_lock while applying user data");
        assert!(
            w.runtime.accounts.borrow().asked.is_empty(),
            "pending user data must apply BEFORE forget_other_accounts settles"
        );
        assert!(
            w.runtime.calls.borrow().is_empty(),
            "pending user data must apply BEFORE reconcile_on_boot"
        );
        events.borrow_mut().push("applied_user_data");
        Ok(true)
    };

    let outcome = w
        .svc()
        .start_with_user_data(&p.id, &EntryRoute::Off, &NoEntryTunnel, None, LogPolicy::default(), &apply)
        .unwrap();
    assert!(matches!(outcome, StartOutcome::Started { .. }));
    assert!(!w.store.machine.held(), "machine_lock released after boot");
    assert_eq!(*events.borrow(), vec!["applied_user_data"]);
    assert!(
        matches!(
            w.runtime.accounts.borrow().asked.as_slice(),
            [AccountAsk::Settle { forget: true, .. }]
        ),
        "forget_other_accounts must run after user data unpack: {:?}",
        w.runtime.accounts.borrow().asked
    );
    assert!(
        !w.store.load(&p.id).unwrap().unwrap().forget_other_accounts,
        "forget_other_accounts cleared after settling"
    );
    assert!(
        w.runtime
            .calls
            .borrow()
            .iter()
            .any(|c| c.starts_with("install ")),
        "reconcile_on_boot ran after user data unpack"
    );
}

#[test]
fn failed_pending_user_data_stops_vm_under_lock_without_clearing_forget_other_accounts() {
    let w = BootWorld::new();
    let profiles = ProfileService::new(&w.store, &FakeHost, &w.vault);
    let mut p = profiles
        .create("ImportedFail", &mut StdRng::seed_from_u64(43))
        .unwrap();
    p.forget_other_accounts = true;
    p.harnesses.insert(Harness::ClaudeCode, "2.1.300".into());
    w.store.save(&p).unwrap();

    let apply = |_pid: &ProfileId| -> Result<bool, AppError> {
        assert!(w.store.machine.held());
        Err(AppError::at("restore user data", "ssh tar extract failed".into()))
    };

    let err = w
        .svc()
        .start_with_user_data(&p.id, &EntryRoute::Off, &NoEntryTunnel, None, LogPolicy::default(), &apply)
        .unwrap_err();
    assert!(err.to_string().contains("ssh tar extract failed"), "{err}");
    assert!(!w.store.machine.held());
    assert_eq!(w.runtime.stops(), 1, "failed unpack must stop the started VM");
    assert!(matches!(
        w.runtime.status(&p.id).unwrap(),
        RuntimeStatus::Stopped { .. }
    ));
    assert!(
        w.runtime.accounts.borrow().asked.is_empty(),
        "must not settle accounts after failed unpack"
    );
    assert!(
        w.store.load(&p.id).unwrap().unwrap().forget_other_accounts,
        "forget_other_accounts stays armed for retry"
    );
}
