//! The host's requests the agent answers, each with its answer's kind.

use std::time::Duration;

use anclav_domain::{
    AccountAnswer, AccountAsk, AddonAnswer, AddonAsk, DataAnswer, DataAsk, DataRefusal, FileAnswer, FileAsk,
    FileRefusal, HarnessStageAnswer, HarnessStageAsk, ModelId, ModelsAsk, ProcessSignal, SignalRefusal,
};
use anclav_guest_protocol::HostMessage;

use super::{ANOTHER, AgentLink, Answer, Unanswered};

impl AgentLink {
    /// An install or a removal: the bytes the packages take.
    pub fn ask(&self, make: impl FnOnce(u64) -> HostMessage, timeout: Duration) -> Result<u64, Unanswered> {
        match self.request(make, timeout)? {
            Answer::Done(result) => result.map_err(Unanswered::Said),
            _ => Err(Unanswered::Said(ANOTHER.into())),
        }
    }

    /// Streams or installs a verified host-cached harness artifact.
    pub fn ask_harness_stage(
        &self,
        ask: HarnessStageAsk,
        timeout: Duration,
    ) -> Result<HarnessStageAnswer, Unanswered> {
        match self.request(|request| HostMessage::HarnessStage { request, ask }, timeout)? {
            Answer::HarnessStage(result) => result.map_err(Unanswered::Said),
            _ => Err(Unanswered::Said(ANOTHER.into())),
        }
    }

    /// Work on the browser's data.
    pub fn ask_data(
        &self,
        ask: DataAsk,
        timeout: Duration,
    ) -> Result<Result<DataAnswer, DataRefusal>, Unanswered> {
        match self.request(|request| HostMessage::BrowserData { request, ask }, timeout)? {
            Answer::Data(result) => Ok(result),
            _ => Err(Unanswered::Said(ANOTHER.into())),
        }
    }

    /// Install or remove a browser extension while the browser is closed.
    pub fn ask_addon(
        &self,
        ask: AddonAsk,
        timeout: Duration,
    ) -> Result<Result<AddonAnswer, DataRefusal>, Unanswered> {
        match self.request(
            |request| HostMessage::BrowserAddonInstall { request, ask },
            timeout,
        )? {
            Answer::Addon(result) => Ok(result),
            _ => Err(Unanswered::Said(ANOTHER.into())),
        }
    }

    /// An endpoint's model list, fetched by the guest.
    pub fn ask_models(&self, ask: ModelsAsk, timeout: Duration) -> Result<Vec<ModelId>, Unanswered> {
        match self.request(|request| HostMessage::Models { request, ask }, timeout)? {
            Answer::Models(result) => result.map_err(Unanswered::Said),
            _ => Err(Unanswered::Said(ANOTHER.into())),
        }
    }

    /// Who is signed in to the harnesses, or a sign-out (ADR 0010).
    pub fn ask_accounts(&self, ask: AccountAsk, timeout: Duration) -> Result<AccountAnswer, Unanswered> {
        match self.request(|request| HostMessage::Accounts { request, ask }, timeout)? {
            Answer::Accounts(result) => result.map_err(Unanswered::Said),
            _ => Err(Unanswered::Said(ANOTHER.into())),
        }
    }

    /// Work on the guest's files as its user (ADR 0017).
    pub fn ask_files(
        &self,
        ask: FileAsk,
        timeout: Duration,
    ) -> Result<Result<FileAnswer, FileRefusal>, Unanswered> {
        match self.request(|request| HostMessage::Files { request, ask }, timeout)? {
            Answer::Files(result) => Ok(result),
            _ => Err(Unanswered::Said(ANOTHER.into())),
        }
    }

    /// Signals a process of the guest.
    pub fn ask_signal(
        &self,
        (pid, started, signal): (u32, u64, ProcessSignal),
        timeout: Duration,
    ) -> Result<Result<(), SignalRefusal>, Unanswered> {
        let make = |request| HostMessage::Signal {
            request,
            pid,
            started,
            signal,
        };
        match self.request(make, timeout)? {
            Answer::Signalled(result) => Ok(result),
            _ => Err(Unanswered::Said(ANOTHER.into())),
        }
    }
}
