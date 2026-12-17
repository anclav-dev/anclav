//! Several accounts of a harness in one profile (ADR 0037). This side keeps
//! the person's names for them and which is in use; the machine keeps each
//! account in the tool's own folder for it and the pointer its launcher reads,
//! told by number only. A machine step is asked first and the profile saved
//! after (never a wait for the guest under the profile's lock); the machine
//! refuses to remove a folder from under a running tool.

use anclav_domain::{
    AccountAnswer, AccountAsk, AccountSet, AccountSetError, Credential, Harness, Profile, ProfileId,
    SettledSet, SlotId, SlotName,
};
use thiserror::Error;

use crate::error::{AppError, StepExt};
use crate::harnesses::{HarnessService, require_running};
use crate::ports::{HarnessAccounts, ImageCatalog, MachineRuntime, ProfileStore};
use crate::stored::{load, update};

/// Why the accounts of a harness could not change.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum AccountsRefusal {
    /// A session runs the tool: a folder it may write its sign-in into stays.
    #[error("{0} is running in the machine: close its sessions first, it could write its sign-in back")]
    InUse(&'static str),
    #[error("several accounts are not offered for {0}")]
    NotOffered(&'static str),
    #[error("{0} uses an API key in this profile: switch it to its account first")]
    UsesKey(&'static str),
    /// The person set the tool's folder variable in the machine: another
    /// account would not be used.
    #[error(
        "{0}'s folder is set by the profile's variables or the machine's shell settings: another account would not be used"
    )]
    OwnFolder(&'static str),
    #[error(transparent)]
    Set(#[from] AccountSetError),
}

impl From<AccountSetError> for AppError {
    fn from(e: AccountSetError) -> Self {
        AccountsRefusal::Set(e).into()
    }
}

/// What the Direct VPS refusal names (ADR 0032): the server user's home has
/// one account per tool.
const FEATURE: &str = "several accounts of an AI agent";

impl<S: ProfileStore, I: ImageCatalog, R: MachineRuntime + HarnessAccounts> HarnessService<'_, S, I, R> {
    /// Adds an account of `harness` named `name` and puts it in use: new
    /// sessions sign in to it. The first time, the account signed in now is
    /// kept as `first`, in the tool's own place.
    pub fn add_account(
        &self,
        id: &ProfileId,
        harness: Harness,
        first: SlotName,
        name: SlotName,
    ) -> Result<AccountSet, AppError> {
        let profile = self.offered(id, harness)?;
        Self::uses_accounts(&profile, harness)?;
        let planned = if let Some(set) = profile.accounts.get(&harness) {
            let mut set = set.clone();
            set.add(name)?;
            set
        } else {
            // Its launcher learns to read the pointer (one written before did not).
            let (set, _) = AccountSet::begin(first, name)?;
            self.relink(id, &profile, harness)?;
            set
        };
        self.settle(id, planned.settled(harness), false)?;
        self.keep(id, harness, Some(planned.clone()))?;
        Ok(planned)
    }

    /// Puts account `to` of `harness` in use: new sessions take it, running
    /// ones keep theirs.
    pub fn switch_account(
        &self,
        id: &ProfileId,
        harness: Harness,
        to: SlotId,
    ) -> Result<AccountSet, AppError> {
        let profile = self.offered(id, harness)?;
        Self::uses_accounts(&profile, harness)?;
        let mut planned = profile
            .accounts
            .get(&harness)
            .cloned()
            .ok_or(AccountSetError::NoSuchSlot)?;
        planned.switch(to)?;
        self.settle(id, planned.settled(harness), false)?;
        self.keep(id, harness, Some(planned.clone()))?;
        Ok(planned)
    }

    /// The person's new name for an account; nothing in the machine changes.
    pub fn rename_account(
        &self,
        id: &ProfileId,
        harness: Harness,
        slot: SlotId,
        name: SlotName,
    ) -> Result<AccountSet, AppError> {
        let (saved, ()) = update(self.store, id, |p| {
            let set = p.accounts.get_mut(&harness).ok_or(AccountSetError::NoSuchSlot)?;
            set.rename(slot, name)?;
            Ok(())
        })?;
        saved
            .accounts
            .get(&harness)
            .cloned()
            .ok_or_else(|| AccountSetError::NoSuchSlot.into())
    }

    /// Leaves the account in use; the first account left is in use then. The
    /// first account (the tool's own place) is only signed out of, its history
    /// and settings kept; any other is removed with its folder. One left in
    /// the tool's own place is a plain sign-in again. Without accounts apart it
    /// is the usual sign-out.
    pub fn leave_account(&self, id: &ProfileId, harness: Harness) -> Result<Option<AccountSet>, AppError> {
        let profile = load(self.store, id)?;
        let Some(set) = profile.accounts.get(&harness).cloned() else {
            self.sign_out(id, harness)?;
            return Ok(None);
        };
        self.offered(id, harness)?;
        if set.active().is_first() {
            self.forget_sign_in(id, harness, SlotId::FIRST)?;
        }
        let left = set.active();
        let next = set
            .without_active()
            .filter(|s| !(s.slots().len() == 1 && s.active().is_first()));
        // Only the account left goes, named: never a folder the set lacks.
        let settled = next
            .as_ref()
            .map_or_else(|| SettledSet::none(harness), |s| s.settled(harness))
            .removing(left);
        self.settle(id, settled, false)?;
        self.keep(id, harness, next.clone())?;
        Ok(next)
    }

    /// Signs out of every account of `harness`: the other accounts' folders
    /// go, then the sign-in in the tool's own place. Also for a harness now
    /// on an API key or removed, whose accounts would stay on the disk.
    pub fn leave_all_accounts(&self, id: &ProfileId, harness: Harness) -> Result<(), AppError> {
        let profile = load(self.store, id)?;
        if profile.is_direct_host() {
            return Err(AppError::DirectHostUnsupported { feature: FEATURE });
        }
        require_running(self.runtime, id)?;
        if profile.accounts.contains_key(&harness) {
            self.settle(id, SettledSet::none(harness), true)?;
            self.keep(id, harness, None)?;
        }
        self.forget_sign_in(id, harness, SlotId::FIRST)
    }

    /// A copy that took none of the other accounts (ADR 0037): their folders
    /// removed in its machine, once; the profile then no longer asks for it.
    pub(crate) fn forget_copied_accounts(&self, id: &ProfileId, profile: &Profile) -> Result<(), AppError> {
        const STEP: &str = "remove the accounts the copy did not take";
        if !profile.forget_other_accounts || profile.is_direct_host() {
            return Ok(());
        }
        // As the copy's boots do: every harness, its own folders kept.
        let ask = AccountAsk::Settle {
            sets: profile.boot_accounts().sets,
            forget: true,
        };
        match self.runtime.accounts(id, ask).step(STEP)? {
            AccountAnswer::Settled => update(self.store, id, |p| {
                p.forget_other_accounts = false;
                Ok(())
            })
            .map(drop),
            answer => Err(refused(&answer, STEP)),
        }
    }

    /// `harness`'s accounts would be used: no variable of the profile's own
    /// moves the tool's folder (it wins over any account, as one in the
    /// machine's shell settings does).
    fn uses_accounts(profile: &Profile, harness: Harness) -> Result<(), AppError> {
        let own = harness
            .account_own_vars()
            .iter()
            .any(|var| profile.variables.iter().any(|v| v.as_str() == *var));
        if own {
            return Err(AccountsRefusal::OwnFolder(harness.title()).into());
        }
        Ok(())
    }

    /// The profile, when `harness` can have accounts apart in its running machine.
    fn offered(&self, id: &ProfileId, harness: Harness) -> Result<Profile, AppError> {
        let profile = load(self.store, id)?;
        if profile.is_direct_host() {
            return Err(AppError::DirectHostUnsupported { feature: FEATURE });
        }
        if !harness.accounts_apart() {
            return Err(AccountsRefusal::NotOffered(harness.title()).into());
        }
        if harness.credential(&profile.signs_in) != Credential::SignIn {
            return Err(AccountsRefusal::UsesKey(harness.title()).into());
        }
        if !profile.harnesses.contains_key(&harness) {
            return Err(AppError::NotInstalled(harness.title(), id.clone()));
        }
        require_running(self.runtime, id)?;
        // A copy's pending cleanup first: a new account never meets a folder
        // of the source's.
        self.forget_copied_accounts(id, &profile)?;
        Ok(profile)
    }

    /// The machine's folders and pointer of one harness made as `settled`
    /// says; with `forget`, all of its folders not kept go.
    fn settle(&self, id: &ProfileId, settled: SettledSet, forget: bool) -> Result<(), AppError> {
        const STEP: &str = "settle the accounts in the machine";
        let ask = AccountAsk::Settle {
            sets: vec![settled],
            forget,
        };
        match self.runtime.accounts(id, ask).step(STEP)? {
            AccountAnswer::Settled => Ok(()),
            answer => Err(refused(&answer, STEP)),
        }
    }

    /// The sign-in of account `slot` forgotten in the machine.
    fn forget_sign_in(&self, id: &ProfileId, harness: Harness, slot: SlotId) -> Result<(), AppError> {
        const STEP: &str = "sign out in the machine";
        let ask = AccountAsk::SignOut {
            harness,
            slot: Some(slot),
        };
        match self.runtime.accounts(id, ask).step(STEP)? {
            AccountAnswer::SignedOut => Ok(()),
            answer => Err(refused(&answer, STEP)),
        }
    }

    /// `harness`'s accounts saved as the machine has them now.
    fn keep(&self, id: &ProfileId, harness: Harness, set: Option<AccountSet>) -> Result<(), AppError> {
        update(self.store, id, |p| {
            match set {
                Some(s) => p.accounts.insert(harness, s),
                None => p.accounts.remove(&harness),
            };
            Ok(())
        })
        .map(drop)
    }
}

/// The machine's refusal, or an answer to another ask.
pub(crate) fn refused(answer: &AccountAnswer, step: &'static str) -> AppError {
    match answer {
        AccountAnswer::InUse { harness } => AccountsRefusal::InUse(harness.title()).into(),
        AccountAnswer::OwnFolder { harness } => AccountsRefusal::OwnFolder(harness.title()).into(),
        _ => AppError::at(step, "the machine answered something else".into()),
    }
}

#[cfg(test)]
#[path = "account_sets_tests.rs"]
mod tests;
