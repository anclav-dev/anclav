//! Who is signed in to a profile's harnesses (ADR 0010): asked of the running
//! machine, which reads the tools' own files as its user and passes out only
//! each account's name and plan; and a sign-out, done there the same way.
//! Nothing of a token reaches this side.

use std::collections::BTreeSet;

use anclav_domain::{Account, AccountAnswer, AccountAsk, Harness, ProfileId};

use crate::account_sets::refused;
use crate::error::{AppError, StepExt};
use crate::harnesses::{HarnessService, require_running};
use crate::ports::{HarnessAccounts, ImageCatalog, MachineRuntime, ProfileStore};
use crate::stored::load;

/// Outcome of asking the running machine which harnesses are signed in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AccountsRead {
    pub accounts: Vec<Account>,
    pub unreadable: Vec<Harness>,
}

impl<S: ProfileStore, I: ImageCatalog, R: MachineRuntime + HarnessAccounts> HarnessService<'_, S, I, R> {
    /// The harnesses signed in to, with whom, and any whose sign-in files
    /// could not be checked, as the running machine tells: every one whose
    /// sign-in it can find, installed or not (a sign-in outlives a removal).
    /// One harness once, in the catalog's order. A copy that took none of the
    /// other accounts has them removed first (ADR 0037).
    pub fn accounts(&self, id: &ProfileId) -> Result<AccountsRead, AppError> {
        let profile = load(self.store, id)?;
        require_running(self.runtime, id)?;
        self.forget_copied_accounts(id, &profile)?;
        let harnesses: Vec<Harness> = Harness::ALL
            .into_iter()
            .filter(|h| h.sign_in().token.is_some())
            .collect();
        let ask = AccountAsk::Read {
            harnesses: harnesses.clone(),
        };
        let AccountAnswer::Accounts { accounts, unreadable } = self
            .runtime
            .accounts(id, ask)
            .step("ask the machine who is signed in")?
        else {
            return Err(other_answer("ask the machine who is signed in"));
        };
        let mut seen = BTreeSet::new();
        let mut found: Vec<Account> = accounts
            .into_iter()
            .filter(|a| harnesses.contains(&a.harness) && seen.insert(a.harness))
            .collect();
        found.sort_by_key(|a| harnesses.iter().position(|h| *h == a.harness));
        let mut bad_seen = BTreeSet::new();
        let mut bad: Vec<Harness> = unreadable
            .into_iter()
            .filter(|h| harnesses.contains(h) && !seen.contains(h) && bad_seen.insert(*h))
            .collect();
        bad.sort_by_key(|h| harnesses.iter().position(|c| c == h));
        Ok(AccountsRead {
            accounts: found,
            unreadable: bad,
        })
    }

    /// Signs `harness` out in the running machine: its sign-in is forgotten
    /// there, as its own logout does.
    pub fn sign_out(&self, id: &ProfileId, harness: Harness) -> Result<(), AppError> {
        const STEP: &str = "sign out in the machine";
        load(self.store, id)?;
        if harness.sign_in().token.is_none() {
            let why = format!("{} keeps no sign-in the machine can forget", harness.title());
            return Err(AppError::at(STEP, why.into()));
        }
        require_running(self.runtime, id)?;
        match self
            .runtime
            .accounts(id, AccountAsk::SignOut { harness, slot: None })
            .step(STEP)?
        {
            AccountAnswer::SignedOut => Ok(()),
            answer => Err(refused(&answer, STEP)),
        }
    }
}

fn other_answer(step: &'static str) -> AppError {
    AppError::at(step, "the machine answered something else".into())
}

#[cfg(test)]
#[path = "accounts_tests.rs"]
mod tests;
