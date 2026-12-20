//! The browser's open tabs for the profile's page (ADR 0009): asked by the
//! page when the profile's row says they changed (`browserTabs`), never on a
//! timer. They come from the machine's memory and go to the page only.

use anclav_domain::BrowserTabs;
use crate::AppHandle;

use crate::error::CommandResult;
use crate::off_main;
use crate::views;

/// The profile's browser's open tabs; none while it is closed or its machine
/// cannot tell (stopped, or started by an older version of the app).
#[tauri::command]
pub async fn browser_tabs(app: AppHandle, id: String) -> CommandResult<BrowserTabs> {
    off_main::run(app, move |_, shared| {
        let id = views::profile_id(&id)?;
        Ok(shared.core.browser().tabs(&id)?)
    })
    .await
}
