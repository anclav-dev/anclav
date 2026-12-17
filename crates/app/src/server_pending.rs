//! Machines on servers until they can run there (ADR 0019, Phase 4): a server
//! profile's machine is stopped, has no disk here, and every action that needs
//! it running or made is the typed [`NotYetOnServer`], which the page words.

use std::path::PathBuf;
use std::time::Duration;

use anclav_domain::{
    AccountAnswer, AccountAsk, AddonAnswer, AddonAsk, DataAnswer, DataAsk, DataRefusal, Endpoint, EnvVar,
    FileAnswer, FileAsk, FileRefusal, FontSystem, GuestVersion, Install, ModelId, ModelsAsk, PlainName,
    ProcessDetail, ProcessSignal, ProfileId, SecretVar, SignalRefusal,
};

use crate::boot::{BootPlan, IdlePolicy, ProjectPlan};
use crate::browser::BrowserRequest;
use crate::error::NotYetOnServer;
use crate::ports::{
    BaseImage, FontDisk, HarnessAccounts, MachineDisks, MachineProcesses, MachineRuntime, PortResult,
    ProcessFeed, RuntimeStatus,
};

#[derive(Debug, Clone, Copy)]
pub struct ServerPending {
    protocol: u32,
}

impl ServerPending {
    /// `protocol`: this computer's runtime's; servers will run the same build.
    pub fn new(protocol: u32) -> Self {
        Self { protocol }
    }
}

fn not_yet<T>(id: &ProfileId) -> PortResult<T> {
    Err(Box::new(NotYetOnServer(id.clone())))
}

const STOPPED: RuntimeStatus = RuntimeStatus::Stopped {
    last: None,
    applied_revision: None,
    error: None,
    idle: false,
};

impl MachineRuntime for ServerPending {
    fn guest_protocol(&self) -> u32 {
        self.protocol
    }
    fn booted_kernel(&self, _: &ProfileId) -> PortResult<Option<PathBuf>> {
        Ok(None)
    }
    fn status(&self, _: &ProfileId) -> PortResult<RuntimeStatus> {
        Ok(STOPPED)
    }
    fn start(&self, id: &ProfileId, _: &BootPlan) -> PortResult<()> {
        not_yet(id)
    }
    fn wait_settled(&self, _: &ProfileId, _: Duration) -> PortResult<RuntimeStatus> {
        Ok(STOPPED)
    }
    fn wait_stopped(&self, _: &ProfileId, _: Duration) -> PortResult<RuntimeStatus> {
        Ok(STOPPED)
    }
    /// Nothing runs, so nothing to stop.
    fn stop(&self, _: &ProfileId, _: Duration) -> PortResult<()> {
        Ok(())
    }
    /// No socket: connecting fails as for any stopped machine.
    fn ssh_socket(&self, _: &ProfileId) -> PathBuf {
        PathBuf::new()
    }
    fn set_projects(&self, id: &ProfileId, _: &[ProjectPlan]) -> PortResult<()> {
        not_yet(id)
    }
    fn accept_file(&self, id: &ProfileId, _: &str, _: &str, _: &str) -> PortResult<()> {
        not_yet(id)
    }
    fn guest_version(&self, id: &ProfileId, _: &str, _: &str) -> PortResult<GuestVersion> {
        not_yet(id)
    }
    fn install(&self, id: &ProfileId, _: &[Install], _: &[EnvVar]) -> PortResult<u64> {
        not_yet(id)
    }
    fn uninstall(&self, id: &ProfileId, _: &[PlainName], _: &[EnvVar]) -> PortResult<()> {
        not_yet(id)
    }
    fn set_idle(&self, _: &ProfileId, _: IdlePolicy) -> PortResult<bool> {
        Ok(false)
    }
    fn set_session_secrets(&self, _: &ProfileId, _: &[SecretVar]) -> PortResult<bool> {
        Ok(false)
    }
    fn set_endpoints(&self, _: &ProfileId, _: &[Endpoint]) -> PortResult<bool> {
        Ok(false)
    }
    fn list_models(&self, id: &ProfileId, _: &ModelsAsk) -> PortResult<Vec<ModelId>> {
        not_yet(id)
    }
    fn unsynced_projects(&self, _: &ProfileId) -> PortResult<Vec<String>> {
        Ok(Vec::new())
    }
    fn browser(&self, id: &ProfileId, _: &BrowserRequest) -> PortResult<()> {
        not_yet(id)
    }
    fn browser_data(&self, id: &ProfileId, _: DataAsk) -> PortResult<Result<DataAnswer, DataRefusal>> {
        not_yet(id)
    }
    fn browser_addon(&self, id: &ProfileId, _: AddonAsk) -> PortResult<Result<AddonAnswer, DataRefusal>> {
        not_yet(id)
    }
    fn files(&self, id: &ProfileId, _: FileAsk) -> PortResult<Result<FileAnswer, FileRefusal>> {
        not_yet(id)
    }
    fn view_socket(&self, _: &ProfileId) -> PathBuf {
        PathBuf::new()
    }
    fn remove(&self, _: &ProfileId) -> PortResult<()> {
        Ok(())
    }
}

impl HarnessAccounts for ServerPending {
    fn accounts(&self, id: &ProfileId, _: AccountAsk) -> PortResult<AccountAnswer> {
        not_yet(id)
    }
}

impl MachineProcesses for ServerPending {
    fn watch_processes(
        &self,
        id: &ProfileId,
        _details: &[ProcessDetail],
    ) -> PortResult<Box<dyn ProcessFeed>> {
        not_yet(id)
    }
    fn signal_process(
        &self,
        id: &ProfileId,
        _: u32,
        _: u64,
        _: ProcessSignal,
    ) -> PortResult<Result<(), SignalRefusal>> {
        not_yet(id)
    }
}

impl MachineDisks for ServerPending {
    fn ensure(&self, id: &ProfileId, _: &BaseImage, _: u32) -> PortResult<PathBuf> {
        not_yet(id)
    }
    fn root_fs_uuid(&self, _: &ProfileId) -> PortResult<Option<String>> {
        Ok(None)
    }
    fn used_bytes(&self, _: &ProfileId) -> PortResult<Option<u64>> {
        Ok(None)
    }
    fn delete(&self, _: &ProfileId) -> PortResult<()> {
        Ok(())
    }
    /// A server keeps none of the person's fonts (they are this computer's).
    fn fonts(&self, _: FontSystem) -> PortResult<Option<FontDisk>> {
        Ok(None)
    }
    fn take_fonts(
        &self,
        _: FontSystem,
        _: &[PathBuf],
        _: &dyn Fn(&str) -> bool,
    ) -> PortResult<Option<FontDisk>> {
        Ok(None)
    }
}
