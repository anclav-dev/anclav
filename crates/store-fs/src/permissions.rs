//! Persistent unified permission & host-local custom tool store (ADR 0038).
//!
//! Stores per-subject capability permissions (`profile:<id>`, `plugin:<id>`) and
//! host-local custom tool paths atomically in `<ANCLAV_HOME>/permissions.json`
//! (`0o600`, temp/fsync/rename), serialized across the desktop app, CLI, and VMM
//! by `<ANCLAV_HOME>/permissions.lock` (ADR 0036, kept outside `locks/` so it
//! can never collide with a profile id named `permissions`).
//!
//! Fails closed on corrupt JSON or symlinks (`O_NOFOLLOW`). Never stores secrets.

use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;

use anclav_app::AdapterError;
pub use anclav_domain::PermissionsState;
use anclav_domain::{CustomTool, Permission};

use crate::json;
use crate::layout::Layout;

type Result<T> = std::result::Result<T, AdapterError>;

/// File name inside the data directory (also listed in `footprint.rs`).
pub const PERMISSIONS_FILE: &str = "permissions.json";
/// Lock file kept beside `settings.lock` and `host-build-trust.lock`, strictly
/// outside `locks/` to avoid colliding with a profile id named `permissions`.
pub const PERMISSIONS_LOCK_FILE: &str = "permissions.lock";

/// Exclusive `flock` guard on `<ANCLAV_HOME>/permissions.lock`, released on drop.
#[derive(Debug)]
#[must_use = "the lock is released when this is dropped"]
pub struct PermissionsLock {
    _file: File,
}

/// File-backed unified permission store under `ANCLAV_HOME`.
#[derive(Debug, Clone)]
pub struct FsPermissions {
    layout: Layout,
}

impl FsPermissions {
    #[must_use]
    pub fn new(layout: Layout) -> Self {
        Self { layout }
    }

    /// Path to `<ANCLAV_HOME>/permissions.json`.
    #[must_use]
    pub fn path(&self) -> PathBuf {
        self.layout.home().join(PERMISSIONS_FILE)
    }

    /// Path to `<ANCLAV_HOME>/permissions.lock`.
    #[must_use]
    pub fn lock_path(&self) -> PathBuf {
        self.layout.home().join(PERMISSIONS_LOCK_FILE)
    }

    /// Acquires the exclusive cross-process lock on `<ANCLAV_HOME>/permissions.lock`.
    pub fn lock(&self) -> Result<PermissionsLock> {
        let lock_path = self.lock_path();
        if let Some(dir) = lock_path.parent() {
            json::private_dir(dir)?;
        }
        let file = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .mode(json::PRIVATE_FILE)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&lock_path)
            .map_err(|e| map_symlink_err(e, PERMISSIONS_LOCK_FILE))?;
        file.lock()?;
        Ok(PermissionsLock { _file: file })
    }

    /// Loads `<ANCLAV_HOME>/permissions.json`, returning an empty state when
    /// the file does not exist yet. Fails closed on corrupt JSON or symlinks.
    pub fn load(&self) -> Result<PermissionsState> {
        self.read_state()
    }

    /// Runs `f` under `<ANCLAV_HOME>/permissions.lock` on the latest on-disk
    /// state and atomically persists any changes with mode `0o600`.
    pub fn update<F, R>(&self, f: F) -> Result<R>
    where
        F: FnOnce(&mut PermissionsState) -> R,
    {
        self.try_update(|state| Ok(f(state)))
    }

    /// Fallible variant of [`Self::update`]: writes nothing if `f` returns an
    /// error or leaves the state unchanged.
    pub fn try_update<F, R>(&self, f: F) -> Result<R>
    where
        F: FnOnce(&mut PermissionsState) -> Result<R>,
    {
        let _guard = self.lock()?;
        let mut state = self.read_state()?;
        let before = state.clone();
        let out = f(&mut state)?;
        if state != before {
            self.write_state(&state)?;
        }
        Ok(out)
    }

    /// Returns the stored permission of `capability` for `subject` (off, ask when unset).
    pub fn get_permission(&self, subject: &str, capability: &str) -> Result<Permission> {
        Ok(self.load()?.get(subject, capability))
    }

    /// Sets `capability` for `subject` under the lock and persists atomically.
    pub fn set_permission(&self, subject: &str, capability: &str, permission: Permission) -> Result<()> {
        self.update(|state| state.set(subject, capability, permission))
    }

    /// Removes all stored permissions and custom tools for `subject` (e.g. on profile delete).
    pub fn forget_subject(&self, subject: &str) -> Result<()> {
        self.update(|state| {
            let _ = state.forget_subject(subject);
        })
    }

    /// Lists host-local custom tools registered for `subject`.
    pub fn custom_tools(&self, subject: &str) -> Result<Vec<CustomTool>> {
        Ok(self.load()?.custom_tools(subject).to_vec())
    }

    /// Validates and saves (or replaces by id) a host-local custom tool for `subject`.
    pub fn add_custom_tool(&self, subject: &str, tool: CustomTool) -> Result<()> {
        self.try_update(|state| state.add_custom_tool(subject, tool).map_err(Into::into))
    }

    /// Removes a host-local custom tool by `tool_id` (and clears its stored grant).
    pub fn remove_custom_tool(&self, subject: &str, tool_id: &str) -> Result<bool> {
        self.update(|state| state.remove_custom_tool(subject, tool_id))
    }

    fn read_state(&self) -> Result<PermissionsState> {
        let path = self.path();
        let mut file = match fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&path)
        {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(PermissionsState::default()),
            Err(e) => return Err(map_symlink_err(e, PERMISSIONS_FILE).into()),
        };
        let meta = file.metadata()?;
        if !meta.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{PERMISSIONS_FILE} must be a regular file"),
            )
            .into());
        }
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        let state: PermissionsState = serde_json::from_slice(&bytes)?;
        Ok(state)
    }

    fn write_state(&self, state: &PermissionsState) -> Result<()> {
        let path = self.path();
        if fs::symlink_metadata(&path).is_ok_and(|meta| meta.file_type().is_symlink()) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{PERMISSIONS_FILE} must not be a symlink"),
            )
            .into());
        }
        crate::data_format::admit(self.layout.home())?;
        Ok(json::write(&path, state)?)
    }
}

fn map_symlink_err(err: io::Error, file_name: &str) -> io::Error {
    if err.raw_os_error() == Some(libc::ELOOP) {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{file_name} must not be a symlink"),
        )
    } else {
        err
    }
}

#[cfg(test)]
#[path = "permissions_tests.rs"]
mod tests;
