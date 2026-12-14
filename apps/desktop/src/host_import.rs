//! Strictly opt-in discovery and import of local host provider/endpoint
//! configurations (`OpenCode`, Claude, Codex, Kimi) into ONE chosen profile.
//!
//! Raw API keys never cross IPC: `discover_host_provider_configs` returns only
//! redacted previews, and `import_host_provider_configs` re-reads selected
//! entries on the backend directly into the target profile's vault.

use anclav_app::{DiscoveredHostConfig, import_host_configs, preview_host_configs};
use anclav_domain::EndpointKind;
use anclav_store_fs::FsHostProviderDiscoverer;
use serde::Serialize;
use tauri::AppHandle;

use crate::error::CommandResult;
use crate::harnesses::{HarnessesView, view};
use crate::off_main;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredHostConfigRow {
    pub id: String,
    pub source: String,
    pub harness: String,
    pub label: String,
    pub destination: &'static str,
    pub kind: Option<&'static str>,
    pub base_url: Option<String>,
    pub models: Vec<String>,
    pub has_api_key: bool,
    pub hints: Vec<String>,
}

impl From<DiscoveredHostConfig> for DiscoveredHostConfigRow {
    fn from(c: DiscoveredHostConfig) -> Self {
        Self {
            id: c.id,
            source: c.source,
            harness: c.harness,
            label: c.label,
            destination: c.destination.id(),
            kind: c.kind.map(EndpointKind::id),
            base_url: c.base_url,
            models: c.models,
            has_api_key: c.has_api_key,
            hints: c.hints,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportHostConfigsResult {
    pub view: HarnessesView,
    pub imported: usize,
    pub skipped: usize,
}

/// Scans this computer read-only when the user explicitly clicks
/// «Import from this computer…», returning strictly redacted previews.
#[tauri::command]
pub async fn discover_host_provider_configs(app: AppHandle) -> CommandResult<Vec<DiscoveredHostConfigRow>> {
    off_main::run(app, move |_, _| {
        let discoverer = FsHostProviderDiscoverer::for_current_user();
        let found = preview_host_configs(&discoverer)?;
        Ok(found.into_iter().map(DiscoveredHostConfigRow::from).collect())
    })
    .await
}

/// Copies ONLY the user-selected local provider configs directly into `id`'s
/// vault on the backend (raw keys never cross IPC).
#[tauri::command]
pub async fn import_host_provider_configs(
    app: AppHandle,
    id: String,
    selected_ids: Vec<String>,
) -> CommandResult<ImportHostConfigsResult> {
    off_main::run(app, move |_, shared| {
        shared.core.prepare_secrets();
        let profile = shared.core.profile(&id)?;
        let discoverer = FsHostProviderDiscoverer::for_current_user();
        let outcome = import_host_configs(
            &shared.core.endpoints(),
            &shared.core.providers(),
            &discoverer,
            &profile.id,
            &selected_ids,
        )?;
        Ok(ImportHostConfigsResult {
            view: view(shared, &profile.id)?,
            imported: outcome.imported,
            skipped: outcome.skipped,
        })
    })
    .await
}
