//! Ports for the shared proxy library: stored proxies, their passwords in the
//! secret vault, and bounded-parallel reachability/location checks.

use std::fmt;

use anclav_domain::{Exit, ProxyCheck, ProxyId, ProxyKind, ProxyNames, ProxySecrets, SavedProxy};

use crate::entry::BootEntry;
use crate::ports::PortResult;

/// Exclusive lock on the proxy library (`proxies.lock`), held until dropped.
#[must_use = "the lock is released when this is dropped"]
pub struct ProxyLock {
    _guard: Box<dyn std::any::Any>,
}

impl ProxyLock {
    pub fn new(guard: impl std::any::Any) -> Self {
        Self {
            _guard: Box::new(guard),
        }
    }
}

impl fmt::Debug for ProxyLock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ProxyLock")
    }
}

/// Fields provided when saving or updating a proxy in the library.
#[derive(Clone)]
pub struct SaveProxyInput {
    pub name: Option<String>,
    pub kind: ProxyKind,
    pub host: String,
    pub port: u16,
    pub user: Option<String>,
    /// `None` keeps an existing password for the same protocol, endpoint and user.
    pub password: Option<String>,
    pub names: ProxyNames,
    pub last_check: Option<ProxyCheck>,
}

impl fmt::Debug for SaveProxyInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SaveProxyInput")
            .field("name", &self.name)
            .field("kind", &self.kind)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("user", &self.user)
            .field("password", &self.password.as_ref().map(|_| "***"))
            .field("names", &self.names)
            .field("last_check", &self.last_check)
            .finish()
    }
}

/// One validated candidate to add during bulk import.
#[derive(Clone)]
pub struct BulkImportItem {
    pub name: Option<String>,
    pub kind: ProxyKind,
    pub host: String,
    pub port: u16,
    pub user: Option<String>,
    pub password: Option<String>,
    pub last_check: Option<ProxyCheck>,
}

impl fmt::Debug for BulkImportItem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BulkImportItem")
            .field("name", &self.name)
            .field("kind", &self.kind)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("user", &self.user)
            .field("password", &self.password.as_ref().map(|_| "***"))
            .field("last_check", &self.last_check)
            .finish()
    }
}

/// Outcome of a bulk import into the shared library.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BulkImportReport {
    pub added: Vec<SavedProxy>,
    pub updated: Vec<SavedProxy>,
    pub skipped_duplicates: usize,
}

/// Saved proxies kept in the data directory (`proxies.json`).
pub trait ProxyStore {
    fn list(&self) -> PortResult<Vec<SavedProxy>>;
    fn load(&self, id: &ProxyId) -> PortResult<Option<SavedProxy>>;
    /// The writes (`save`, `save_all`, `delete`) are made under [`ProxyStore::lock`]
    /// only: the store checks the data's format there.
    fn save(&self, proxy: &SavedProxy) -> PortResult<()>;
    fn save_all(&self, proxies: &[SavedProxy]) -> PortResult<()>;
    fn delete(&self, id: &ProxyId) -> PortResult<()>;
    /// Exclusive lock held across read-modify-write transactions on `proxies.json`.
    fn lock(&self) -> PortResult<ProxyLock>;
}

/// Each saved proxy's password, kept in the secret store apart from `proxies.json`.
pub trait ProxyVault {
    fn get(&self, id: &ProxyId) -> PortResult<ProxySecrets>;
    fn set(&self, id: &ProxyId, secrets: &ProxySecrets) -> PortResult<()>;
}

/// Bounded-parallel reachability and exit-location check for multiple proxies,
/// each asked through `entry` (ADR 0029), never from this computer while it is a hop.
pub trait ProxyBatchCheck {
    fn check_many(
        &self,
        entry: &BootEntry,
        proxies: &[(String, Exit)],
        on_result: &mut dyn FnMut(String, ProxyCheck),
    ) -> PortResult<Vec<(String, ProxyCheck)>>;
}

/// An empty proxy store for callers and tests that never reference saved proxies.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoProxies;

impl ProxyStore for NoProxies {
    fn list(&self) -> PortResult<Vec<SavedProxy>> {
        Ok(Vec::new())
    }
    fn load(&self, _: &ProxyId) -> PortResult<Option<SavedProxy>> {
        Ok(None)
    }
    fn save(&self, _: &SavedProxy) -> PortResult<()> {
        Ok(())
    }
    fn save_all(&self, _: &[SavedProxy]) -> PortResult<()> {
        Ok(())
    }
    fn delete(&self, _: &ProxyId) -> PortResult<()> {
        Ok(())
    }
    fn lock(&self) -> PortResult<ProxyLock> {
        Ok(ProxyLock::new(()))
    }
}
