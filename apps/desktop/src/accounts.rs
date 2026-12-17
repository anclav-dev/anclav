//! Who is signed in to a profile's harnesses (ADR 0010): each account's name
//! and plan as the running machine tells them, and signing one out there; a
//! harness's several accounts (ADR 0037).
//! Asked when the «Providers» section shows and after a sign-in terminal
//! closes, never on a timer.

use anclav_app::{AccountsRead, AccountsRefusal, AppError};
use anclav_domain::{Account, AccountSet, AccountSetError, Harness, ProfileId, SlotId, SlotName};
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::Shared;
use crate::error::{Code, CommandError, CommandResult};
use crate::harnesses::HarnessesView;
use crate::off_main;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountRow {
    pub id: &'static str,
    /// An email or a name, when the tool keeps one.
    pub who: Option<String>,
    pub plan: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessAccountsView {
    pub stopped: bool,
    pub accounts: Vec<AccountRow>,
    pub unreadable: Vec<&'static str>,
}

fn row(a: Account) -> AccountRow {
    AccountRow {
        id: a.harness.id(),
        who: a.who.map(String::from),
        plan: a.plan.map(String::from),
    }
}

/// The harnesses signed in to, as the running machine tells; `stopped: true`
/// while the machine is stopped so the UI never mistakes it for signed out.
#[tauri::command]
pub async fn harness_accounts(app: AppHandle, id: String) -> CommandResult<HarnessAccountsView> {
    off_main::run(app, move |app, shared| {
        let profile = shared.core.profile(&id)?;
        match shared.core.harnesses().accounts(&profile.id) {
            Ok(found) => Ok(noted(app, shared, &profile.id, found)),
            Err(AppError::NotRunning(_)) => Ok(HarnessAccountsView {
                stopped: true,
                accounts: Vec::new(),
                unreadable: Vec::new(),
            }),
            Err(e) => Err(e.into()),
        }
    })
    .await
}

/// Signs a harness out in the running machine; answers who is signed in then.
#[tauri::command]
pub async fn harness_sign_out(
    app: AppHandle,
    id: String,
    harness: String,
) -> CommandResult<HarnessAccountsView> {
    off_main::run(app, move |app, shared| {
        let profile = shared.core.profile(&id)?;
        let h = Harness::from_id(&harness)
            .ok_or_else(|| CommandError::internal(format!("unknown harness {harness}")))?;
        let svc = shared.core.harnesses();
        svc.sign_out(&profile.id, h)?;
        Ok(noted(app, shared, &profile.id, svc.accounts(&profile.id)?))
    })
    .await
}

/// Who is signed in goes to the profile's events when it changed (by name of
/// the harness only: who and which plan stay on this screen).
fn noted(app: &AppHandle, shared: &Shared, id: &ProfileId, found: AccountsRead) -> HarnessAccountsView {
    let titles: Vec<&str> = found.accounts.iter().map(|a| a.harness.title()).collect();
    crate::events::accounts(app, &shared.core, id, &titles);
    HarnessAccountsView {
        stopped: false,
        accounts: found.accounts.into_iter().map(row).collect(),
        unreadable: found.unreadable.into_iter().map(Harness::id).collect(),
    }
}

/// A harness's accounts on its card (ADR 0037): the person's names, the
/// numbers the page asks by, and the one in use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountSetRow {
    pub slots: Vec<AccountSlotRow>,
    pub active: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountSlotRow {
    pub id: u8,
    pub name: String,
}

pub(crate) fn set_row(set: &AccountSet) -> AccountSetRow {
    AccountSetRow {
        slots: set
            .slots()
            .iter()
            .map(|s| AccountSlotRow {
                id: s.id.get(),
                name: s.name.as_str().to_owned(),
            })
            .collect(),
        active: set.active().get(),
    }
}

/// What the page asks of a harness's accounts.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "do", rename_all = "camelCase")]
pub enum AccountChange {
    /// Another account, put in use; `first`: the name of the one signed in now,
    /// when the harness has none apart yet.
    Add {
        first: String,
        name: String,
    },
    Switch {
        slot: u8,
    },
    Rename {
        slot: u8,
        name: String,
    },
    /// Sign out of the account in use, or of all of them.
    Leave {
        all: bool,
    },
}

/// Changes a harness's accounts in the running machine; answers the
/// profile's harnesses then.
#[tauri::command]
pub async fn harness_accounts_change(
    app: AppHandle,
    id: String,
    harness: String,
    change: AccountChange,
) -> CommandResult<HarnessesView> {
    off_main::run(app, move |_, shared| {
        let profile = shared.core.profile(&id)?;
        let h = Harness::from_id(&harness)
            .ok_or_else(|| CommandError::internal(format!("unknown harness {harness}")))?;
        let svc = shared.core.harnesses();
        let name = |s: String| SlotName::try_from(s).map_err(AppError::from);
        let slot = |n: u8| SlotId::try_from(n).map_err(AppError::from);
        match change {
            AccountChange::Add { first, name: next } => {
                svc.add_account(&profile.id, h, name(first)?, name(next)?)
                    .map(drop)?;
            }
            AccountChange::Switch { slot: n } => svc.switch_account(&profile.id, h, slot(n)?).map(drop)?,
            AccountChange::Rename { slot: n, name: next } => {
                svc.rename_account(&profile.id, h, slot(n)?, name(next)?)
                    .map(drop)?;
            }
            AccountChange::Leave { all: false } => svc.leave_account(&profile.id, h).map(drop)?,
            AccountChange::Leave { all: true } => svc.leave_all_accounts(&profile.id, h)?,
        }
        crate::harnesses::view(shared, &profile.id)
    })
    .await
}

/// The page's words for why the accounts could not change.
pub(crate) fn command_error(r: &AccountsRefusal) -> CommandError {
    let (why, harness) = match r {
        AccountsRefusal::InUse(h) => ("inUse", *h),
        AccountsRefusal::NotOffered(h) => ("notOffered", *h),
        AccountsRefusal::UsesKey(h) => ("usesKey", *h),
        AccountsRefusal::OwnFolder(h) => ("ownFolder", *h),
        AccountsRefusal::Set(e) => (set_why(e), ""),
    };
    CommandError::new(Code::Accounts)
        .with("why", why)
        .with("harness", harness)
}

const fn set_why(e: &AccountSetError) -> &'static str {
    match e {
        AccountSetError::Full => "full",
        AccountSetError::NameTaken => "nameTaken",
        AccountSetError::Name => "name",
        AccountSetError::NoSuchSlot | AccountSetError::SlotId => "noSuchSlot",
        AccountSetError::Invalid => "invalid",
    }
}
