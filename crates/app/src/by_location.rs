//! One runtime and one set of disks over two (ADR 0019): a profile's calls go
//! to this computer's or to its server's, by the profile's location. The use
//! cases see one port and do not change.

use std::path::PathBuf;
use std::time::Duration;

use anclav_domain::{
    AccountAnswer, AccountAsk, AddonAnswer, AddonAsk, Answer, BrowserTabs, DataAnswer, DataAsk, DataRefusal,
    Endpoint, EnvVar, ExitAddress, FileAnswer, FileAsk, FileRefusal, FontSystem, Grant, GuestVersion,
    HarnessStageAnswer, HarnessStageAsk, IdleReason, Install, JournalEntry, ModelId, ModelsAsk, PlainName,
    ProcessDetail, ProcessSignal, Profile, ProfileId, SecretVar, SignalRefusal, SyncReport, ToolAsk, ToolRun,
};

use crate::boot::{BootPlan, EnabledToolPlan, IdlePolicy, ProjectPlan};
use crate::browser::BrowserRequest;
use crate::journal::{JournalPage, RequestJournal};
use crate::ports::{
    BaseImage, FontDisk, HarnessAccounts, MachineDisks, MachineProcesses, MachineRuntime, PortResult,
    ProcessFeed, ProfileStore, RuntimeStatus,
};

/// `local` for profiles here, `server` for profiles on a server.
#[derive(Debug)]
pub struct ByLocation<L, R, S> {
    local: L,
    server: R,
    store: S,
}

impl<L, R, S: ProfileStore> ByLocation<L, R, S> {
    pub fn new(local: L, server: R, store: S) -> Self {
        Self { local, server, store }
    }

    /// This computer's part, for what only it has (its processes' usage, the
    /// files it watches).
    pub fn local(&self) -> &L {
        &self.local
    }

    /// The remote servers' part, for server-wide metadata such as observed boot ids.
    pub fn server(&self) -> &R {
        &self.server
    }

    /// A profile that does not exist (any more) is asked of this computer's
    /// part, which knows it as stopped.
    fn on_server(&self, id: &ProfileId) -> PortResult<bool> {
        Ok(self.store.load(id)?.is_some_and(|p| !p.location.is_local()))
    }
}

impl<L: MachineRuntime, R: MachineRuntime, S> ByLocation<L, R, S> {
    /// Like [`MachineRuntime::reported_status`], routing directly from `profile.location`
    /// without re-reading `profile.json` from the store.
    pub fn reported_status_for(&self, profile: &Profile) -> PortResult<RuntimeStatus> {
        if profile.location.is_local() {
            self.local.reported_status(&profile.id)
        } else {
            self.server.reported_status(&profile.id)
        }
    }

    /// Like [`MachineRuntime::status`], routing directly from `profile.location`
    /// without re-reading `profile.json` from the store.
    pub fn status_for(&self, profile: &Profile) -> PortResult<RuntimeStatus> {
        if profile.location.is_local() {
            self.local.status(&profile.id)
        } else {
            self.server.status(&profile.id)
        }
    }

    /// Like [`MachineRuntime::ssh_socket`], routing directly from `profile.location`
    /// without re-reading `profile.json` from the store.
    pub fn ssh_socket_for(&self, profile: &Profile) -> PathBuf {
        if profile.location.is_local() {
            self.local.ssh_socket(&profile.id)
        } else {
            self.server.ssh_socket(&profile.id)
        }
    }
}

impl<L: MachineDisks, R: MachineDisks, S> ByLocation<L, R, S> {
    /// Like [`MachineDisks::used_bytes`], routing directly from `profile.location`
    /// without re-reading `profile.json` from the store.
    pub fn used_bytes_for(&self, profile: &Profile) -> PortResult<Option<u64>> {
        if profile.location.is_local() {
            self.local.used_bytes(&profile.id)
        } else {
            self.server.used_bytes(&profile.id)
        }
    }
}

/// Calls `$call` on the part the profile `$id` lives in.
macro_rules! route {
    ($s:ident, $id:expr, $call:ident($($arg:expr),*)) => {
        if $s.on_server($id)? {
            $s.server.$call($($arg),*)
        } else {
            $s.local.$call($($arg),*)
        }
    };
}

/// The same for calls that cannot fail: a profile that cannot be read is taken
/// as here (its next fallible call reports why).
macro_rules! route_path {
    ($s:ident, $id:expr, $call:ident) => {
        if $s.on_server($id).unwrap_or(false) {
            $s.server.$call($id)
        } else {
            $s.local.$call($id)
        }
    };
}

impl<L: MachineRuntime, R: MachineRuntime, S: ProfileStore> MachineRuntime for ByLocation<L, R, S> {
    /// One version of the app speaks one guest protocol, here and on servers.
    fn guest_protocol(&self) -> u32 {
        self.local.guest_protocol()
    }
    fn booted_kernel(&self, id: &ProfileId) -> PortResult<Option<PathBuf>> {
        route!(self, id, booted_kernel(id))
    }
    fn status(&self, id: &ProfileId) -> PortResult<RuntimeStatus> {
        route!(self, id, status(id))
    }
    fn reported_status(&self, id: &ProfileId) -> PortResult<RuntimeStatus> {
        route!(self, id, reported_status(id))
    }
    fn check_exit(&self, id: &ProfileId) -> PortResult<RuntimeStatus> {
        route!(self, id, check_exit(id))
    }
    fn can_start(&self, id: &ProfileId) -> PortResult<()> {
        route!(self, id, can_start(id))
    }
    fn start(&self, id: &ProfileId, plan: &BootPlan) -> PortResult<()> {
        route!(self, id, start(id, plan))
    }
    fn wait_settled(&self, id: &ProfileId, timeout: Duration) -> PortResult<RuntimeStatus> {
        route!(self, id, wait_settled(id, timeout))
    }
    fn wait_stopped(&self, id: &ProfileId, timeout: Duration) -> PortResult<RuntimeStatus> {
        route!(self, id, wait_stopped(id, timeout))
    }
    fn stop(&self, id: &ProfileId, timeout: Duration) -> PortResult<()> {
        route!(self, id, stop(id, timeout))
    }
    fn ssh_socket(&self, id: &ProfileId) -> PathBuf {
        route_path!(self, id, ssh_socket)
    }
    fn set_projects(&self, id: &ProfileId, projects: &[ProjectPlan]) -> PortResult<()> {
        route!(self, id, set_projects(id, projects))
    }
    fn rescan_project(&self, id: &ProfileId, name: &str) -> PortResult<()> {
        route!(self, id, rescan_project(id, name))
    }
    fn set_host_build_mode(&self, id: &ProfileId, mode: anclav_domain::HostBuildMode) -> PortResult<()> {
        route!(self, id, set_host_build_mode(id, mode))
    }
    fn set_computer_tools(
        &self,
        id: &ProfileId,
        tools: &[EnabledToolPlan],
        read_roots: &[PathBuf],
    ) -> PortResult<()> {
        route!(self, id, set_computer_tools(id, tools, read_roots))
    }
    fn set_tool_grant(&self, id: &ProfileId, tool_id: &str, grant: Grant) -> PortResult<()> {
        route!(self, id, set_tool_grant(id, tool_id, grant))
    }
    fn tool_asks(&self, id: &ProfileId) -> PortResult<Vec<ToolAsk>> {
        route!(self, id, tool_asks(id))
    }
    fn answer_tool_ask(&self, id: &ProfileId, ask_id: &str, answer: Answer) -> PortResult<()> {
        route!(self, id, answer_tool_ask(id, ask_id, answer))
    }
    fn drain_tool_runs(&self, id: &ProfileId) -> PortResult<Vec<ToolRun>> {
        route!(self, id, drain_tool_runs(id))
    }
    fn accept_file(&self, id: &ProfileId, project: &str, path: &str, hash: &str) -> PortResult<()> {
        route!(self, id, accept_file(id, project, path, hash))
    }
    fn guest_version(&self, id: &ProfileId, project: &str, path: &str) -> PortResult<GuestVersion> {
        route!(self, id, guest_version(id, project, path))
    }
    fn install(&self, id: &ProfileId, packages: &[Install], environment: &[EnvVar]) -> PortResult<u64> {
        route!(self, id, install(id, packages, environment))
    }
    fn harness_stage(&self, id: &ProfileId, ask: HarnessStageAsk) -> PortResult<HarnessStageAnswer> {
        route!(self, id, harness_stage(id, ask))
    }
    fn uninstall(&self, id: &ProfileId, packages: &[PlainName], environment: &[EnvVar]) -> PortResult<()> {
        route!(self, id, uninstall(id, packages, environment))
    }
    fn set_idle(&self, id: &ProfileId, idle: IdlePolicy) -> PortResult<bool> {
        route!(self, id, set_idle(id, idle))
    }
    fn touch_activity(&self, id: &ProfileId, reason: IdleReason) -> PortResult<()> {
        route!(self, id, touch_activity(id, reason))
    }
    fn snooze_idle(&self, id: &ProfileId, duration: Duration) -> PortResult<bool> {
        route!(self, id, snooze_idle(id, duration))
    }
    fn browser_viewer(&self, id: &ProfileId, active: bool) -> PortResult<()> {
        route!(self, id, browser_viewer(id, active))
    }
    fn set_exit_pin(&self, id: &ProfileId, pin: &anclav_domain::ExitPin) -> PortResult<bool> {
        route!(self, id, set_exit_pin(id, pin))
    }
    fn port_open(&self, id: &ProfileId, guest_port: u16) -> PortResult<u16> {
        route!(self, id, port_open(id, guest_port))
    }
    fn port_close(&self, id: &ProfileId, guest_port: u16) -> PortResult<()> {
        route!(self, id, port_close(id, guest_port))
    }
    fn set_pinned_ports(&self, id: &ProfileId, ports: &[u16]) -> PortResult<bool> {
        route!(self, id, set_pinned_ports(id, ports))
    }
    fn set_session_secrets(&self, id: &ProfileId, secrets: &[SecretVar]) -> PortResult<bool> {
        route!(self, id, set_session_secrets(id, secrets))
    }
    fn set_endpoints(&self, id: &ProfileId, endpoints: &[Endpoint]) -> PortResult<bool> {
        route!(self, id, set_endpoints(id, endpoints))
    }
    fn list_models(&self, id: &ProfileId, ask: &ModelsAsk) -> PortResult<Vec<ModelId>> {
        route!(self, id, list_models(id, ask))
    }
    fn unsynced_projects(&self, id: &ProfileId) -> PortResult<Vec<String>> {
        route!(self, id, unsynced_projects(id))
    }
    fn project_report(&self, id: &ProfileId, name: &str) -> PortResult<Option<SyncReport>> {
        route!(self, id, project_report(id, name))
    }
    fn exit_address(&self, id: &ProfileId, again: bool) -> PortResult<Option<ExitAddress>> {
        route!(self, id, exit_address(id, again))
    }
    fn new_tor_circuit(&self, id: &ProfileId) -> PortResult<()> {
        route!(self, id, new_tor_circuit(id))
    }
    fn browser_tabs(&self, id: &ProfileId) -> PortResult<BrowserTabs> {
        route!(self, id, browser_tabs(id))
    }
    fn browser(&self, id: &ProfileId, request: &BrowserRequest) -> PortResult<()> {
        route!(self, id, browser(id, request))
    }
    fn browser_data(&self, id: &ProfileId, ask: DataAsk) -> PortResult<Result<DataAnswer, DataRefusal>> {
        route!(self, id, browser_data(id, ask))
    }
    fn browser_addon(&self, id: &ProfileId, ask: AddonAsk) -> PortResult<Result<AddonAnswer, DataRefusal>> {
        route!(self, id, browser_addon(id, ask))
    }
    fn files(&self, id: &ProfileId, ask: FileAsk) -> PortResult<Result<FileAnswer, FileRefusal>> {
        route!(self, id, files(id, ask))
    }
    fn view_socket(&self, id: &ProfileId) -> PathBuf {
        route_path!(self, id, view_socket)
    }
    fn remove(&self, id: &ProfileId) -> PortResult<()> {
        route!(self, id, remove(id))
    }
    fn copy_records(&self, id: &ProfileId, into: &std::path::Path) -> PortResult<()> {
        route!(self, id, copy_records(id, into))
    }
    fn remove_unencrypted_records(&self, id: &ProfileId) -> PortResult<()> {
        route!(self, id, remove_unencrypted_records(id))
    }
}

impl<L: MachineDisks, R: MachineDisks, S: ProfileStore> MachineDisks for ByLocation<L, R, S> {
    fn ensure(&self, id: &ProfileId, image: &BaseImage, size_gib: u32) -> PortResult<PathBuf> {
        route!(self, id, ensure(id, image, size_gib))
    }
    fn ensure_in(
        &self,
        mount_dir: &std::path::Path,
        image: &BaseImage,
        size_mib: u32,
    ) -> PortResult<PathBuf> {
        self.local.ensure_in(mount_dir, image, size_mib)
    }
    fn copy_to_encrypted_dir(&self, id: &ProfileId, mount_dir: &std::path::Path) -> PortResult<bool> {
        self.local.copy_to_encrypted_dir(id, mount_dir)
    }
    fn remove_unencrypted_disk(&self, id: &ProfileId) -> PortResult<()> {
        self.local.remove_unencrypted_disk(id)
    }
    fn clone_disk(&self, src: &ProfileId, dst: &ProfileId) -> PortResult<bool> {
        self.local.clone_disk(src, dst)
    }
    fn copy_encrypted_disk(
        &self,
        src_mount_dir: &std::path::Path,
        dst_id: &ProfileId,
        dst_mount_dir: &std::path::Path,
    ) -> PortResult<bool> {
        self.local
            .copy_encrypted_disk(src_mount_dir, dst_id, dst_mount_dir)
    }
    fn root_fs_uuid(&self, id: &ProfileId) -> PortResult<Option<String>> {
        route!(self, id, root_fs_uuid(id))
    }
    fn root_fs_uuid_at(&self, disk: &std::path::Path) -> PortResult<Option<String>> {
        self.local.root_fs_uuid_at(disk)
    }
    fn used_bytes(&self, id: &ProfileId) -> PortResult<Option<u64>> {
        route!(self, id, used_bytes(id))
    }
    fn delete(&self, id: &ProfileId) -> PortResult<()> {
        route!(self, id, delete(id))
    }
    /// The person's fonts are this computer's (ADR 0013): a profile on a
    /// server is not given them (`since_boot::fonts_for`).
    fn fonts(&self, system: FontSystem) -> PortResult<Option<FontDisk>> {
        self.local.fonts(system)
    }
    fn take_fonts(
        &self,
        system: FontSystem,
        from: &[PathBuf],
        keep: &dyn Fn(&str) -> bool,
    ) -> PortResult<Option<FontDisk>> {
        self.local.take_fonts(system, from, keep)
    }
}

#[cfg(test)]
#[path = "by_location_tests.rs"]
mod tests;

impl<L: RequestJournal, R: RequestJournal, S: ProfileStore> RequestJournal for ByLocation<L, R, S> {
    fn rows(&self, id: &ProfileId, after: u64) -> PortResult<JournalPage> {
        route!(self, id, rows(id, after))
    }
    fn entry(&self, id: &ProfileId, row: u64) -> PortResult<Option<JournalEntry>> {
        route!(self, id, entry(id, row))
    }
    fn clear(&self, id: &ProfileId) -> PortResult<()> {
        route!(self, id, clear(id))
    }
}

impl<L: HarnessAccounts, R: HarnessAccounts, S: ProfileStore> HarnessAccounts for ByLocation<L, R, S> {
    fn accounts(&self, id: &ProfileId, ask: AccountAsk) -> PortResult<AccountAnswer> {
        route!(self, id, accounts(id, ask))
    }
}

impl<L: MachineProcesses, R: MachineProcesses, S: ProfileStore> MachineProcesses for ByLocation<L, R, S> {
    fn watch_processes(&self, id: &ProfileId, details: &[ProcessDetail]) -> PortResult<Box<dyn ProcessFeed>> {
        route!(self, id, watch_processes(id, details))
    }
    fn signal_process(
        &self,
        id: &ProfileId,
        pid: u32,
        started: u64,
        signal: ProcessSignal,
    ) -> PortResult<Result<(), SignalRefusal>> {
        route!(self, id, signal_process(id, pid, started, signal))
    }
}
