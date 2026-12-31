//! The profiles and the vault in memory.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use anclav_domain::{HarnessPermissions, Profile, ProfileId, ProfileSecrets, ProxyId, ProxySecrets, VaultId};

use crate::ports::{MachineState, PortResult, ProfileLock, ProfileStore, ProxyVault, SecretVault};

#[derive(Debug, Default)]
pub struct FakeStore {
    profiles: RefCell<BTreeMap<ProfileId, Profile>>,
    pub broken: RefCell<Vec<crate::ports::UnreadableProfile>>,
    states: RefCell<BTreeMap<ProfileId, MachineState>>,
    permissions: RefCell<BTreeMap<ProfileId, HarnessPermissions>>,
    /// A change another writer saves before the next lock is had (it held the
    /// lock first).
    pub saved_meanwhile: RefCell<Option<Profile>>,
    /// What other threads wait for the lock to do: each goes once the lock is
    /// next let go.
    pub waiting: Waiting,
    /// The machine's lock: how often it was taken, and whether it is held now.
    pub machine: MachineLockLog,
    /// The disposable profiles whose session holds their lease.
    pub leased: Leases,
    /// Set: saving a profile fails (a full disk).
    pub fail_save: RefCell<bool>,
    /// Profiles marked made but not whole yet.
    pub unfinished: RefCell<std::collections::BTreeSet<ProfileId>>,
    /// Profiles whose lock another process holds for long (an encryption): a
    /// try is refused, and a wait for it fails the test.
    pub busy: RefCell<std::collections::BTreeSet<ProfileId>>,
}

/// Leases held now, shared with each held lease, which gives itself up when dropped.
#[derive(Debug, Clone, Default)]
pub struct Leases(Rc<RefCell<std::collections::BTreeSet<ProfileId>>>);

impl Leases {
    pub fn held(&self, id: &ProfileId) -> bool {
        self.0.borrow().contains(id)
    }
}

struct LeaseHeld(Leases, ProfileId);

impl Drop for LeaseHeld {
    fn drop(&mut self) {
        (self.0).0.borrow_mut().remove(&self.1);
    }
}

/// Shared with the held machine lock, which clears `held` when dropped.
#[derive(Debug, Clone, Default)]
pub struct MachineLockLog(Rc<RefCell<(u32, bool)>>);

impl MachineLockLog {
    pub fn taken(&self) -> u32 {
        self.0.borrow().0
    }
    pub fn held(&self) -> bool {
        self.0.borrow().1
    }
}

struct MachineHeld(MachineLockLog);

impl Drop for MachineHeld {
    fn drop(&mut self) {
        (self.0).0.borrow_mut().1 = false;
    }
}

/// What other threads wait to do, at a moment the fakes choose: once a profile's
/// lock is let go ([`FakeStore::waiting`]), while the guest applies its device
/// (`FakeRuntime::while_provisioning`).
#[derive(Clone, Default)]
pub struct Waiting(Rc<RefCell<Vec<Work>>>);

/// What one other thread does.
type Work = Box<dyn FnOnce()>;

impl Waiting {
    pub fn push(&self, work: impl FnOnce() + 'static) {
        self.0.borrow_mut().push(Box::new(work));
    }

    /// Their moment came: each goes once.
    pub fn run(&self) {
        let waited = std::mem::take(&mut *self.0.borrow_mut());
        for work in waited {
            work();
        }
    }
}

impl std::fmt::Debug for Waiting {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Waiting({})", self.0.borrow().len())
    }
}

/// A held fake lock: who waited goes when it is dropped.
struct Released(Waiting);

impl Drop for Released {
    fn drop(&mut self) {
        self.0.run();
    }
}

impl ProfileStore for FakeStore {
    fn list(&self) -> PortResult<Vec<Profile>> {
        Ok(self.profiles.borrow().values().cloned().collect())
    }
    fn unreadable(&self) -> PortResult<Vec<crate::ports::UnreadableProfile>> {
        Ok(self.broken.borrow().clone())
    }
    fn load(&self, id: &ProfileId) -> PortResult<Option<Profile>> {
        Ok(self.profiles.borrow().get(id).cloned())
    }
    fn save(&self, profile: &Profile) -> PortResult<()> {
        if *self.fail_save.borrow() {
            return Err("no space left on device".into());
        }
        self.profiles
            .borrow_mut()
            .insert(profile.id.clone(), profile.clone());
        Ok(())
    }
    /// A profile made meanwhile (`saved_meanwhile`) lands first.
    fn create(&self, profile: &Profile) -> PortResult<bool> {
        if let Some(p) = self.saved_meanwhile.take() {
            self.profiles.borrow_mut().insert(p.id.clone(), p);
        }
        let mut all = self.profiles.borrow_mut();
        if all.contains_key(&profile.id) {
            return Ok(false);
        }
        all.insert(profile.id.clone(), profile.clone());
        Ok(true)
    }
    /// One thread: nothing to wait for, but another writer's change may land,
    /// and what waits for the lock goes when it is let go.
    fn lock(&self, id: &ProfileId) -> PortResult<ProfileLock> {
        assert!(
            !self.busy.borrow().contains(id),
            "waited for {id}'s lock, which another process holds for long"
        );
        if let Some(p) = self.saved_meanwhile.take() {
            self.profiles.borrow_mut().insert(p.id.clone(), p);
        }
        Ok(ProfileLock::new(Released(self.waiting.clone())))
    }
    fn try_lock(&self, id: &ProfileId) -> PortResult<Option<ProfileLock>> {
        if self.busy.borrow().contains(id) {
            return Ok(None);
        }
        self.lock(id).map(Some)
    }
    /// Taken again while held, the real lock would wait for itself forever.
    fn machine_lock(&self, _id: &ProfileId) -> PortResult<ProfileLock> {
        let mut log = self.machine.0.borrow_mut();
        assert!(!log.1, "the machine's lock is taken while this thread holds it");
        *log = (log.0 + 1, true);
        Ok(ProfileLock::new(MachineHeld(self.machine.clone())))
    }
    /// One thread: nothing to wait for.
    fn claims_lock(&self) -> PortResult<ProfileLock> {
        Ok(ProfileLock::new(()))
    }
    fn try_lease(&self, id: &ProfileId) -> PortResult<Option<ProfileLock>> {
        if !self.leased.0.borrow_mut().insert(id.clone()) {
            return Ok(None);
        }
        Ok(Some(ProfileLock::new(LeaseHeld(self.leased.clone(), id.clone()))))
    }
    fn set_unfinished(&self, id: &ProfileId, unfinished: bool) -> PortResult<()> {
        let mut marks = self.unfinished.borrow_mut();
        if unfinished {
            marks.insert(id.clone());
        } else {
            marks.remove(id);
        }
        Ok(())
    }
    fn unfinished(&self) -> PortResult<Vec<ProfileId>> {
        Ok(self.unfinished.borrow().iter().cloned().collect())
    }
    fn delete(&self, id: &ProfileId) -> PortResult<()> {
        self.profiles.borrow_mut().remove(id);
        self.unfinished.borrow_mut().remove(id);
        Ok(())
    }
    fn state(&self, id: &ProfileId) -> PortResult<MachineState> {
        Ok(self.states.borrow().get(id).cloned().unwrap_or_default())
    }
    fn set_state(&self, id: &ProfileId, state: &MachineState) -> PortResult<()> {
        self.states.borrow_mut().insert(id.clone(), state.clone());
        Ok(())
    }
    fn harness_permissions(&self, id: &ProfileId) -> PortResult<HarnessPermissions> {
        Ok(self.permissions.borrow().get(id).cloned().unwrap_or_default())
    }
    fn set_harness_permissions(&self, id: &ProfileId, permissions: &HarnessPermissions) -> PortResult<()> {
        self.permissions
            .borrow_mut()
            .insert(id.clone(), permissions.clone());
        Ok(())
    }
}

#[derive(Debug, Default)]
pub struct FakeVault {
    kept: RefCell<BTreeMap<VaultId, ProfileSecrets>>,
    proxies: RefCell<BTreeMap<ProxyId, ProxySecrets>>,
    pub fail_proxy: RefCell<Option<ProxyId>>,
    /// Set: profile secrets cannot be written (a locked store, a lost key).
    pub fail_set: RefCell<bool>,
}

impl SecretVault for FakeVault {
    fn get(&self, key: &VaultId) -> PortResult<ProfileSecrets> {
        Ok(self.kept.borrow().get(key).cloned().unwrap_or_default())
    }
    fn set(&self, key: &VaultId, secrets: &ProfileSecrets) -> PortResult<()> {
        if *self.fail_set.borrow() {
            return Err("the secret store cannot be written".into());
        }
        if secrets.is_empty() {
            self.kept.borrow_mut().remove(key);
        } else {
            self.kept.borrow_mut().insert(key.clone(), secrets.clone());
        }
        Ok(())
    }
    fn keys(&self) -> PortResult<Vec<VaultId>> {
        Ok(self.kept.borrow().keys().cloned().collect())
    }
}

impl ProxyVault for FakeVault {
    fn get(&self, id: &ProxyId) -> PortResult<ProxySecrets> {
        Ok(self.proxies.borrow().get(id).cloned().unwrap_or_default())
    }
    fn set(&self, id: &ProxyId, secrets: &ProxySecrets) -> PortResult<()> {
        if self.fail_proxy.borrow().as_ref() == Some(id) {
            return Err("cannot write proxy password".into());
        }
        if secrets.is_empty() {
            self.proxies.borrow_mut().remove(id);
        } else {
            self.proxies.borrow_mut().insert(id.clone(), secrets.clone());
        }
        Ok(())
    }
}
