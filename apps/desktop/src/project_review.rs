//! Project files held for review (ADR 0006): the machine changed a file that tools
//! on this computer run by themselves (`.mcp.json`, git hooks, editor tasks). The
//! person sees how the machine's version differs from the file here and accepts
//! exactly that version. The same use case as `anclav project diff` and `accept`.

use serde::Serialize;
use crate::AppHandle;

use crate::error::CommandResult;
use crate::off_main;
use crate::views::profile_id;

/// The machine's version of a file waiting for review.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewView {
    pub path: String,
    /// The version shown: what «Accept» applies, and only it.
    pub hash: String,
    pub size: u64,
    /// The unified diff of the file here against the machine's version; none
    /// when that version is not text, or too long to show.
    pub diff: Option<String>,
}

#[tauri::command]
pub async fn project_review(
    app: AppHandle,
    id: String,
    name: String,
    path: String,
) -> CommandResult<ReviewView> {
    off_main::run(app, move |_, shared| {
        let seen = shared.core.review().look(&profile_id(&id)?, &name, &path)?;
        Ok(ReviewView {
            path,
            hash: seen.hash,
            size: seen.size,
            diff: seen.diff,
        })
    })
    .await
}

/// Applies the version the person looked at (`hash`); a version changed since is
/// refused. The next sync brings it here.
#[tauri::command]
pub async fn project_accept(
    app: AppHandle,
    id: String,
    name: String,
    path: String,
    hash: String,
) -> CommandResult<()> {
    off_main::run(app, move |_, shared| {
        Ok(shared
            .core
            .review()
            .accept(&profile_id(&id)?, &name, &path, &hash)?)
    })
    .await
}
