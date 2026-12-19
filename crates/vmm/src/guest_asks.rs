//! The host's requests the agent answers, each with its answer's kind.

use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anclav_domain::{
    AccountAnswer, AccountAsk, AddonAnswer, AddonAsk, DataAnswer, DataAsk, DataRefusal, Endpoint, FileAnswer,
    FileAsk, FileRefusal, HarnessStageAnswer, HarnessStageAsk, ModelId, ModelsAsk, ProcessSignal, SecretVar,
    SignalRefusal,
};
use anclav_guest_protocol::HostMessage;

use super::{ANOTHER, AgentLink, Answer, Unanswered};

impl AgentLink {
    /// The sessions' keys from now on: told to the agent when it is connected,
    /// kept for its next connection either way.
    pub fn set_secrets(&self, secrets: Vec<SecretVar>) {
        let mut conn = self.conn();
        conn.tell(&HostMessage::Secrets {
            secrets: secrets.clone(),
        });
        conn.secrets = secrets;
    }

    /// The endpoints as they are now.
    pub fn endpoints(&self) -> Vec<Endpoint> {
        self.conn().endpoints.clone()
    }

    /// The endpoints from now on, as the keys are.
    pub fn set_endpoints(&self, endpoints: Vec<Endpoint>) {
        let mut conn = self.conn();
        conn.tell(&HostMessage::Endpoints {
            endpoints: endpoints.clone(),
        });
        conn.endpoints = endpoints;
    }

    /// Enabled computer tool names from now on (ADR 0038), used by unit tests.
    #[cfg(test)]
    pub fn set_computer_tools(&self, generation: u64, tools: Vec<String>) {
        let mut conn = self.conn();
        if generation < conn.tools_gen {
            return;
        }
        conn.tools_gen = generation;
        conn.tell(&HostMessage::ComputerTools { tools: tools.clone() });
        conn.computer_tools = tools;
    }

    /// Tells an agent that sets the machine's clock this computer's time: at
    /// each connection, and when this computer woke from sleep (the machine's
    /// clock stood still meanwhile). False when no such agent is connected.
    pub fn set_clock(&self) -> bool {
        let Ok(now) = SystemTime::now().duration_since(UNIX_EPOCH) else {
            return false;
        };
        let unix_ms = u64::try_from(now.as_millis()).unwrap_or(u64::MAX);
        self.sets_clock.load(Ordering::Acquire) && self.tell(&HostMessage::Clock { unix_ms })
    }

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

    /// Work on the guest's files as its user (ADR 0017). A move is never sent
    /// to an agent that did not say it moves files: it could not read it.
    pub fn ask_files(
        &self,
        ask: FileAsk,
        timeout: Duration,
    ) -> Result<Result<FileAnswer, FileRefusal>, Unanswered> {
        if matches!(ask, FileAsk::Move { .. }) && !self.moves_files.load(Ordering::Acquire) {
            return Ok(Err(FileRefusal::OlderImage));
        }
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
