//! Persistent server auto-start state (ADR 0019, Phase 6).
//!
//! Stores per-server `last_boot_id` and `wanted_running` profiles atomically in
//! `<ANCLAV_HOME>/server-autostart.json` (`0o600`, temp/fsync/rename),
//! serialized across threads and processes by `<ANCLAV_HOME>/server-autostart.lock`
//! (kept outside `locks/` so it can never collide with a profile id lock).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::PathBuf;

use anclav_app::{AdapterError, RebootCheck, ServerAutoStartStore};
use anclav_domain::{ProfileId, ServerId, parse_boot_id};
use serde::{Deserialize, Serialize};

use crate::json;
use crate::layout::Layout;

type Result<T> = std::result::Result<T, AdapterError>;

/// File name inside the data directory (also listed in `footprint.rs`).
pub const SERVER_AUTOSTART_FILE: &str = "server-autostart.json";
/// Lock file kept beside `settings.lock` and `host-build-trust.lock`, strictly
/// outside `locks/` to avoid colliding with a profile named `server-autostart`.
pub const SERVER_AUTOSTART_LOCK_FILE: &str = "server-autostart.lock";

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ServerEntry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_boot_id: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    wanted_running: BTreeSet<ProfileId>,
}

impl ServerEntry {
    fn is_empty(&self) -> bool {
        self.last_boot_id.is_none() && self.wanted_running.is_empty()
    }
}

type AutoStartTable = BTreeMap<ServerId, ServerEntry>;

/// File-backed [`ServerAutoStartStore`] under `ANCLAV_HOME`.
#[derive(Debug, Clone)]
pub struct FsServerAutoStartStore {
    layout: Layout,
}

impl FsServerAutoStartStore {
    #[must_use]
    pub fn new(layout: Layout) -> Self {
        Self { layout }
    }

    fn file(&self) -> PathBuf {
        self.layout.home().join(SERVER_AUTOSTART_FILE)
    }

    fn lock_file(&self) -> PathBuf {
        self.layout.home().join(SERVER_AUTOSTART_LOCK_FILE)
    }

    fn read_table(&self) -> Result<AutoStartTable> {
        let bytes = match fs::read(self.file()) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
            Err(e) => return Err(e.into()),
        };
        match serde_json::from_slice::<AutoStartTable>(&bytes) {
            Ok(table) => Ok(table),
            Err(e) => {
                eprintln!("anclav: ignoring corrupt {SERVER_AUTOSTART_FILE}: {e}");
                Ok(BTreeMap::new())
            }
        }
    }

    fn write_table(&self, table: &AutoStartTable) -> Result<()> {
        crate::data_format::admit(self.layout.home())?;
        Ok(json::write(&self.file(), table)?)
    }

    fn with_lock<T>(&self, f: impl FnOnce(&mut AutoStartTable) -> Result<(T, bool)>) -> Result<T> {
        let _guard = json::hold(&self.lock_file(), false)?;
        let mut table = self.read_table()?;
        let (out, changed) = f(&mut table)?;
        if changed {
            self.write_table(&table)?;
        }
        Ok(out)
    }
}

impl ServerAutoStartStore for FsServerAutoStartStore {
    fn mark_running(&self, server: &ServerId, profile: &ProfileId) -> Result<()> {
        self.with_lock(|table| {
            let inserted = table
                .entry(server.clone())
                .or_default()
                .wanted_running
                .insert(profile.clone());
            Ok(((), inserted))
        })
    }

    fn mark_stopped(&self, server: &ServerId, profile: &ProfileId) -> Result<()> {
        self.with_lock(|table| {
            let Some(entry) = table.get_mut(server) else {
                return Ok(((), false));
            };
            let removed = entry.wanted_running.remove(profile);
            if entry.is_empty() {
                table.remove(server);
            }
            Ok(((), removed))
        })
    }

    fn forget_profile(&self, profile: &ProfileId) -> Result<()> {
        self.with_lock(|table| {
            let mut changed = false;
            for entry in table.values_mut() {
                changed |= entry.wanted_running.remove(profile);
            }
            if changed {
                table.retain(|_, entry| !entry.is_empty());
            }
            Ok(((), changed))
        })
    }

    fn forget_server(&self, server: &ServerId) -> Result<()> {
        self.with_lock(|table| Ok(((), table.remove(server).is_some())))
    }

    fn record_boot_id(&self, server: &ServerId, boot_id: &str) -> Result<RebootCheck> {
        let clean = parse_boot_id(boot_id).ok_or("invalid server boot id")?;
        self.with_lock(|table| {
            let entry = table.entry(server.clone()).or_default();
            match entry.last_boot_id.as_deref() {
                None => {
                    entry.last_boot_id = Some(clean);
                    Ok((RebootCheck::FirstSeen, true))
                }
                Some(prev) if prev == clean => Ok((RebootCheck::SameBoot, false)),
                Some(_) => {
                    entry.last_boot_id = Some(clean);
                    let wanted = entry.wanted_running.iter().cloned().collect();
                    Ok((RebootCheck::Rebooted { wanted }, true))
                }
            }
        })
    }
}

#[cfg(test)]
#[path = "server_autostart_tests.rs"]
mod tests;
