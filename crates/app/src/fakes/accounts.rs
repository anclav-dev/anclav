//! The machine's sign-ins, as the guest would tell them.

use anclav_domain::{Account, AccountAnswer, AccountAsk, ProfileId};

use super::FakeRuntime;
use crate::ports::{HarnessAccounts, PortResult};

#[derive(Debug, Default)]
pub struct FakeAccounts {
    /// What the machine tells, as it tells it (the use case orders it).
    pub signed_in: Vec<Account>,
    /// Every ask, in order.
    pub asked: Vec<AccountAsk>,
}

impl HarnessAccounts for FakeRuntime {
    fn accounts(&self, id: &ProfileId, ask: AccountAsk) -> PortResult<AccountAnswer> {
        self.running(id)?;
        let mut accounts = self.accounts.borrow_mut();
        accounts.asked.push(ask.clone());
        Ok(match ask {
            AccountAsk::Read { .. } => AccountAnswer::Accounts {
                accounts: accounts.signed_in.clone(),
            },
            AccountAsk::SignOut { harness } => {
                accounts.signed_in.retain(|a| a.harness != harness);
                AccountAnswer::SignedOut
            }
        })
    }
}
