//! Cached status and server `boot_id` state for [`RemoteMachines`]: fast-path
//! status reads over an already-forwarded `control.sock`, unreachable fallback,
//! and per-server boot tracking.

use std::path::PathBuf;
use std::sync::PoisonError;
use std::time::{SystemTime, UNIX_EPOCH};

use anclav_app::{
    AdapterError, BaseImage, FontDisk, HarnessAccounts, JournalPage, MachineDisks, MachineProcesses,
    MachineReach, ProcessFeed, ProfileStore, RequestJournal, RuntimeStatus, SecretVault, ServerStore,
    ServerVault,
};
use anclav_domain::{
    AccountAnswer, AccountAsk, CryptState, FontSystem, JournalEntry, MachineCommand, ProcessDetail,
    ProcessSignal, Profile, ProfileId, ServerId, SignalRefusal,
};
use anclav_vmm_client::status;
use anclav_vmm_protocol::{ControlRequest, ControlResponse};

use crate::machine_direct::DIRECT_FORWARDED;
use crate::machine_files;
use crate::machines::{FORWARDED, RemoteMachines, Result};

/// What the app last knew of a machine on a server.
#[derive(Debug, Default, Clone)]
pub(crate) struct Known {
    /// Its last status while it was reached.
    pub(crate) last: Option<RuntimeStatus>,
    /// Since when its server has not been reached.
    pub(crate) unreached_since: Option<u64>,
}

fn now_s() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl<P, S, K> RemoteMachines<P, S, K> {
    /// Latest `boot_id` reported by `server`'s helper, if observed in this session.
    pub fn last_boot_id(&self, server: &ServerId) -> Option<String> {
        self.boot_ids
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(server)
            .cloned()
    }

    /// Snapshot of all `(ServerId, boot_id)` pairs observed from server helper reports.
    pub fn seen_boot_ids(&self) -> Vec<(ServerId, String)> {
        self.boot_ids
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }

    /// Drops any cached `boot_id` observed for `server` (called when a server is removed).
    pub fn forget_boot_id(&self, server: &ServerId) {
        self.boot_ids
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(server);
    }
}

impl<P: ProfileStore, S: ServerStore, K: ServerVault + SecretVault> RemoteMachines<P, S, K> {
    pub(crate) fn remember(&self, id: &ProfileId, status: &RuntimeStatus) {
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        let k = known.entry(id.clone()).or_default();
        k.last = Some(status.clone());
        k.unreached_since = None;
    }

    /// Last known status without talking to the server (for non-blocking UI lists).
    pub(crate) fn cached_status(&self, id: &ProfileId) -> RuntimeStatus {
        let known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(k) = known.get(id) else {
            return status::stopped(None, String::new);
        };
        let Some(mut s) = k.last.clone() else {
            return status::stopped(None, String::new);
        };
        if let (Some(since), RuntimeStatus::Running { reach, .. }) = (k.unreached_since, &mut s) {
            *reach = MachineReach::Unreachable { since };
        }
        drop(known);
        let s = self.with_direct_ports(id, s);
        self.with_projects(id, s)
    }

    /// What is shown while the server does not answer: the machine as last
    /// seen, marked unreachable (it runs on meanwhile), or the error itself
    /// when it was never seen running.
    pub(crate) fn unreached(&self, id: &ProfileId, e: AdapterError) -> Result<RuntimeStatus> {
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        let k = known.entry(id.clone()).or_default();
        let since = *k.unreached_since.get_or_insert_with(now_s);
        let Some(mut last @ RuntimeStatus::Running { .. }) = k.last.clone() else {
            return Err(e);
        };
        drop(known);
        if let RuntimeStatus::Running { reach, .. } = &mut last {
            *reach = MachineReach::Unreachable { since };
        }
        Ok(self.with_projects(id, last))
    }

    /// Fast-path status read over an already-forwarded local `control.sock`:
    /// avoids spawning SSH or running `systemctl` on the server while all
    /// forwarded sockets are live. Returns `None` when any forwarded socket is
    /// absent or `control.sock` does not answer, or a Direct VPS machine's keys
    /// are to be served from here, falling back to [`Self::read`].
    pub(crate) fn fast_status(&self, id: &ProfileId) -> Option<RuntimeStatus> {
        let dir = self.dir(id);
        let profile = self.profiles.load(id).ok().flatten();
        let is_direct = profile.as_ref().is_some_and(Profile::is_direct_host);
        // A Direct VPS machine no process serves goes the long way, where this
        // one takes serving over; so does one this process serves for a run
        // that ended, to let it go. One another process serves is only read.
        if is_direct
            && (self.serves_old_run(id)
                || (!self
                    .vault_proxies
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .contains_key(id)
                    && self.could_serve(id)))
        {
            return None;
        }
        if self.serves_old_bridge_run(id)
            || (profile.as_ref().is_some_and(|p| p.host_build_mode.is_enabled())
                && !self.has_active_bridge(id)
                && self.could_serve_bridge(id))
        {
            return None;
        }
        let required: &[&str] = if is_direct { &DIRECT_FORWARDED } else { &FORWARDED };
        if !required.iter().all(|s| dir.join(s).exists()) {
            return None;
        }
        let vm = anclav_vmm_client::control::request(&dir, &ControlRequest::Status)
            .ok()
            .flatten()?;
        let mut s = status::running(vm, &dir);
        if let RuntimeStatus::Running { reach, .. } = &mut s {
            *reach = MachineReach::Connected;
        }
        if let Some(profile) = profile {
            self.reconcile_sync(&profile, &s);
        }
        let s = self.with_direct_ports(id, s);
        let s = self.with_projects(id, s);
        self.remember(id, &s);
        Some(s)
    }
}

impl<P: ProfileStore, S: ServerStore, K: ServerVault + SecretVault> RequestJournal
    for RemoteMachines<P, S, K>
{
    fn rows(&self, id: &ProfileId, after: u64) -> Result<JournalPage> {
        if let Some(rows) = self
            .vault_proxies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            .map(|h| h.journal_rows(after))
        {
            return Ok(JournalPage {
                running: true,
                reading: true,
                rows,
            });
        }
        let dir = self.dir(id);
        match anclav_vmm_client::control::journal(&dir, &ControlRequest::Journal { after })? {
            Some(ControlResponse::Journal { reading, rows }) => Ok(JournalPage {
                running: true,
                reading,
                rows,
            }),
            Some(_) => Err("the VMM answered something else to a journal request".into()),
            None => Ok(JournalPage::default()),
        }
    }

    fn entry(&self, id: &ProfileId, row: u64) -> Result<Option<JournalEntry>> {
        if let Some(entry) = self
            .vault_proxies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            .map(|h| h.journal_entry(row))
        {
            return Ok(entry);
        }
        let dir = self.dir(id);
        match anclav_vmm_client::control::journal(&dir, &ControlRequest::JournalEntry { id: row })? {
            Some(ControlResponse::JournalEntry { entry }) => Ok(entry.map(|e| *e)),
            Some(_) => Err("the VMM answered something else to a journal request".into()),
            None => Ok(None),
        }
    }

    fn clear(&self, id: &ProfileId) -> Result<()> {
        if let Some(handle) = self
            .vault_proxies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
        {
            handle.journal_clear();
            return Ok(());
        }
        let dir = self.dir(id);
        match anclav_vmm_client::control::journal(&dir, &ControlRequest::JournalClear)? {
            Some(ControlResponse::Journal { .. }) | None => Ok(()),
            Some(_) => Err("the VMM answered something else to a journal request".into()),
        }
    }
}

impl<P: ProfileStore, S: ServerStore, K: ServerVault + SecretVault> HarnessAccounts
    for RemoteMachines<P, S, K>
{
    fn accounts(&self, id: &ProfileId, ask: AccountAsk) -> std::result::Result<AccountAnswer, AdapterError> {
        let is_read = matches!(ask, AccountAsk::Read { .. });
        let is_direct = self
            .profiles
            .load(id)
            .ok()
            .flatten()
            .is_some_and(|p| p.is_direct_host());
        match self.machine(id).accounts(ask) {
            Ok(answer) => Ok(answer),
            Err(e) if is_read && is_direct && e.to_string().contains("not available in Direct VPS mode") => {
                Ok(AccountAnswer::Accounts {
                    accounts: Vec::new(),
                    unreadable: Vec::new(),
                })
            }
            Err(e) => Err(e),
        }
    }
}

impl<P: ProfileStore, S: ServerStore, K: ServerVault + SecretVault> MachineProcesses
    for RemoteMachines<P, S, K>
{
    fn watch_processes(&self, id: &ProfileId, details: &[ProcessDetail]) -> Result<Box<dyn ProcessFeed>> {
        self.machine(id).watch_processes(details)
    }
    fn signal_process(
        &self,
        id: &ProfileId,
        pid: u32,
        started: u64,
        signal: ProcessSignal,
    ) -> Result<std::result::Result<(), SignalRefusal>> {
        self.machine(id).signal_process(pid, started, signal)
    }
}

impl<P: ProfileStore, S: ServerStore, K: ServerVault + SecretVault> MachineDisks for RemoteMachines<P, S, K> {
    /// The image's root goes up once (checked by sha256), the disk is made
    /// from it there.
    fn ensure(&self, id: &ProfileId, image: &BaseImage, size_mib: u32) -> Result<PathBuf> {
        let (profile, server) = self.profile_and_server(id)?;
        let report = self.helper(&server, id, &MachineCommand::Status, &[])?;
        self.ensure_unlocked(&profile, &server, &report)?;
        let made: Result<PathBuf> = (|| {
            machine_files::put(&self.remote, &self.sums, &server, &report.data, &image.rootfs)?;
            let disk = MachineCommand::Disk {
                image: image.id.clone(),
                size_mib,
            };
            let made = self.helper(&server, id, &disk, &[])?;
            made.disk
                .map(|d| PathBuf::from(d.as_str()))
                .ok_or_else(|| "the server made no disk".into())
        })();
        if made.is_err() && profile.encrypted {
            let _ = self.helper(&server, id, &MachineCommand::Lock, &[]);
        }
        made
    }
    fn root_fs_uuid(&self, id: &ProfileId) -> Result<Option<String>> {
        let (profile, server) = self.profile_and_server(id)?;
        if profile.is_direct_host() {
            return Ok(None);
        }
        let report = self.helper(&server, id, &MachineCommand::Status, &[])?;
        if !profile.encrypted || report.crypt != CryptState::Locked {
            return Ok(report.root_uuid);
        }
        self.ensure_unlocked(&profile, &server, &report)?;
        Ok(self.helper(&server, id, &MachineCommand::Status, &[])?.root_uuid)
    }
    fn used_bytes(&self, _: &ProfileId) -> Result<Option<u64>> {
        Ok(None)
    }
    fn delete(&self, id: &ProfileId) -> Result<()> {
        let (profile, server) = self.profile_and_server(id)?;
        if profile.is_direct_host() {
            self.helper(&server, id, &MachineCommand::ForgetDirect, &[])?;
            return Ok(());
        }
        if profile.encrypted {
            self.helper(&server, id, &MachineCommand::Lock, &[])?;
        }
        self.helper(&server, id, &MachineCommand::Forget, &[])?;
        Ok(())
    }
    /// The person's fonts are this computer's (`ByLocation` keeps them here).
    fn fonts(&self, _: FontSystem) -> Result<Option<FontDisk>> {
        Ok(None)
    }
    fn take_fonts(&self, _: FontSystem, _: &[PathBuf], _: &dyn Fn(&str) -> bool) -> Result<Option<FontDisk>> {
        Ok(None)
    }
}
