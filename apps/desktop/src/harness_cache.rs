//! Host-side SHA-256-verified harness binary cache commands for Settings → Storage.

use serde::Serialize;
use crate::AppHandle;

use crate::core::Core;
use crate::error::CommandResult;
use crate::off_main;
use crate::settings::{AppSettingsView, view};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessCacheEntryView {
    pub id: &'static str,
    pub title: &'static str,
    pub arch: String,
    pub version: String,
    pub size: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessCacheView {
    pub count: usize,
    pub total_bytes: u64,
    pub entries: Vec<HarnessCacheEntryView>,
}

/// What clearing the host harness cache freed, with the settings after.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClearedHarnessCache {
    pub count: usize,
    pub bytes: u64,
    pub settings: AppSettingsView,
}

pub fn harness_cache_view(core: &Core) -> CommandResult<HarnessCacheView> {
    let summary = core.harness_cache_service().status()?;
    Ok(HarnessCacheView {
        count: summary.count,
        total_bytes: summary.total_bytes,
        entries: summary
            .entries
            .into_iter()
            .map(|e| HarnessCacheEntryView {
                id: e.harness.id(),
                title: e.harness.title(),
                arch: e.arch.into(),
                version: e.version.into(),
                size: e.size,
            })
            .collect(),
    })
}

#[tauri::command]
pub async fn harness_cache_status(app: AppHandle) -> CommandResult<HarnessCacheView> {
    off_main::run(app, |_, shared| harness_cache_view(&shared.core)).await
}

#[tauri::command]
pub async fn clear_harness_cache(app: AppHandle) -> CommandResult<ClearedHarnessCache> {
    off_main::run(app, |_, shared| {
        let cleared = shared.core.harness_cache_service().clear()?;
        Ok(ClearedHarnessCache {
            count: cleared.count,
            bytes: cleared.bytes,
            settings: view(&shared.core)?,
        })
    })
    .await
}
