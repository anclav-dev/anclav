//! In-memory proxy store for testing use cases without files.

use std::cell::RefCell;

use anclav_domain::{ProxyId, SavedProxy};

use crate::ports::{PortResult, ProxyLock, ProxyStore};

#[derive(Debug, Default)]
pub struct FakeProxies {
    items: RefCell<Vec<SavedProxy>>,
}

impl ProxyStore for FakeProxies {
    fn list(&self) -> PortResult<Vec<SavedProxy>> {
        Ok(self.items.borrow().clone())
    }

    fn load(&self, id: &ProxyId) -> PortResult<Option<SavedProxy>> {
        Ok(self.items.borrow().iter().find(|p| &p.id == id).cloned())
    }

    fn save(&self, proxy: &SavedProxy) -> PortResult<()> {
        let mut items = self.items.borrow_mut();
        match items.iter_mut().find(|p| p.id == proxy.id) {
            Some(slot) => *slot = proxy.clone(),
            None => items.push(proxy.clone()),
        }
        Ok(())
    }

    fn save_all(&self, proxies: &[SavedProxy]) -> PortResult<()> {
        *self.items.borrow_mut() = proxies.to_vec();
        Ok(())
    }

    fn delete(&self, id: &ProxyId) -> PortResult<()> {
        self.items.borrow_mut().retain(|p| &p.id != id);
        Ok(())
    }

    fn lock(&self) -> PortResult<ProxyLock> {
        Ok(ProxyLock::new(()))
    }
}
