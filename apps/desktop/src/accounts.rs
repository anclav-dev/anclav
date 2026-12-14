//! Who is signed in to a profile's harnesses (ADR 0010): each account's name
//! and plan as the running machine tells them, and signing one out there.
//! Asked when the «Providers» section shows and after a sign-in terminal
//! closes, never on a timer.

use anclav_app::AppError;
use anclav_domain::{Account, Harness, ProfileId};
use serde::Serialize;
use tauri::AppHandle;

use crate::Shared;
use crate::error::{CommandError, CommandResult};
use crate::off_main;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountRow {
    pub id: &'static str,
    /// An email or a name, when the tool keeps one.
    pub who: Option<String>,
    pub plan: Option<String>,
}

fn row(a: Account) -> AccountRow {
    AccountRow {
        id: a.harness.id(),
        who: a.who.map(String::from),
        plan: a.plan.map(String::from),
    }
}

/// The harnesses signed in to, as the running machine tells; none while it
/// is stopped.
#[tauri::command]
pub async fn harness_accounts(app: AppHandle, id: String) -> CommandResult<Vec<AccountRow>> {
    off_main::run(app, move |app, shared| {
        let profile = shared.core.profile(&id)?;
        match shared.core.harnesses().accounts(&profile.id) {
            Ok(found) => Ok(noted(app, shared, &profile.id, found)),
            Err(AppError::NotRunning(_)) => Ok(Vec::new()),
            Err(e) => Err(e.into()),
        }
    })
    .await
}

/// Signs a harness out in the running machine; answers who is signed in then.
#[tauri::command]
pub async fn harness_sign_out(app: AppHandle, id: String, harness: String) -> CommandResult<Vec<AccountRow>> {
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
fn noted(app: &AppHandle, shared: &Shared, id: &ProfileId, found: Vec<Account>) -> Vec<AccountRow> {
    let titles: Vec<&str> = found.iter().map(|a| a.harness.title()).collect();
    crate::events::accounts(app, &shared.core, id, &titles);
    found.into_iter().map(row).collect()
}
