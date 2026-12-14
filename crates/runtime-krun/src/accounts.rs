//! The harnesses' accounts of a running machine (ADR 0010), through its VMM.

use anclav_app::{AdapterError, HarnessAccounts};
use anclav_domain::{AccountAnswer, AccountAsk, ProfileId};

use crate::KrunRuntime;

impl HarnessAccounts for KrunRuntime {
    fn accounts(&self, id: &ProfileId, ask: AccountAsk) -> Result<AccountAnswer, AdapterError> {
        self.machine(id).accounts(ask)
    }
}
