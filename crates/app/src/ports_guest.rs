//! Asks of a running machine's guest: the harnesses' accounts (ADR 0010),
//! read and signed out in the machine as its user, only names and plans
//! coming out; and its processes, watched while the person looks at them.

use anclav_domain::{
    AccountAnswer, AccountAsk, ProcessDetail, ProcessSample, ProcessSignal, ProfileId, SignalRefusal,
};

use super::PortResult;

pub trait HarnessAccounts {
    /// Asks the running machine about its harnesses' accounts.
    fn accounts(&self, id: &ProfileId, ask: AccountAsk) -> PortResult<AccountAnswer>;
}

pub trait MachineProcesses {
    /// Starts watching the running machine's processes: the guest samples
    /// them only while some feed is open, with the costlier numbers of
    /// `details` (the views shown) while this one is.
    fn watch_processes(&self, id: &ProfileId, details: &[ProcessDetail]) -> PortResult<Box<dyn ProcessFeed>>;

    /// Signals a process of the running machine, if it is still the one that
    /// started at `started`.
    fn signal_process(
        &self,
        id: &ProfileId,
        pid: u32,
        started: u64,
        signal: ProcessSignal,
    ) -> PortResult<Result<(), SignalRefusal>>;
}

/// The samples of one watch, about one a second.
pub trait ProcessFeed: Send {
    /// The next sample; none once the watch ended (closed, or the machine
    /// stopped).
    fn next(&mut self) -> Option<ProcessSample>;

    /// Ends the watch from another thread: a waiting `next` answers none.
    fn closer(&self) -> Box<dyn Fn() + Send + Sync>;
}
