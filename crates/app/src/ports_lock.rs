//! A profile's locks as the use cases hold them.

/// A profile's lock, held until dropped ([`crate::ProfileStore::lock`], [`crate::ProfileStore::machine_lock`]).
#[must_use = "the lock is released when this is dropped"]
pub struct ProfileLock {
    _guard: Box<dyn std::any::Any>,
}

impl ProfileLock {
    /// Holds `guard` (whatever keeps the adapter's lock) until dropped.
    pub fn new(guard: impl std::any::Any) -> Self {
        Self {
            _guard: Box::new(guard),
        }
    }
}

impl std::fmt::Debug for ProfileLock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ProfileLock")
    }
}
