//! The machine's sign-ins, as the guest would tell them.

use anclav_domain::{Account, AccountAnswer, AccountAsk, Harness, ProfileId};

use super::FakeRuntime;
use crate::ports::{HarnessAccounts, PortResult};

#[derive(Debug, Default)]
pub struct FakeAccounts {
    /// What the machine tells, as it tells it (the use case orders it).
    pub signed_in: Vec<Account>,
    /// Harnesses whose sign-in files could not be read.
    pub unreadable: Vec<Harness>,
    /// Every ask, in order.
    pub asked: Vec<AccountAsk>,
    /// A session runs this harness: a sign-out or a removal is refused.
    pub running: Option<Harness>,
}

impl HarnessAccounts for FakeRuntime {
    fn accounts(&self, id: &ProfileId, ask: AccountAsk) -> PortResult<AccountAnswer> {
        self.running(id)?;
        let mut accounts = self.accounts.borrow_mut();
        accounts.asked.push(ask.clone());
        let running = accounts.running;
        Ok(match ask {
            AccountAsk::Read { .. } => AccountAnswer::Accounts {
                accounts: accounts.signed_in.clone(),
                unreadable: accounts.unreadable.clone(),
            },
            AccountAsk::SignOut { harness, .. } if running == Some(harness) => {
                AccountAnswer::InUse { harness }
            }
            AccountAsk::SignOut { harness, .. } => {
                accounts.signed_in.retain(|a| a.harness != harness);
                AccountAnswer::SignedOut
            }
            // Only a removal waits for the tool, as in the machine.
            AccountAsk::Settle { sets, forget } => {
                match sets
                    .iter()
                    .find(|s| (forget || !s.remove.is_empty()) && Some(s.harness) == running)
                {
                    Some(s) => AccountAnswer::InUse { harness: s.harness },
                    None => AccountAnswer::Settled,
                }
            }
            AccountAsk::Sweep => AccountAnswer::Settled,
        })
    }
}
