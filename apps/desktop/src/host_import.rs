//! Strictly opt-in discovery and 1-click import of local host provider/endpoint
//! configurations (`OpenCode`, Claude Code, Codex, Kimi, Copilot, Cursor,
//! Antigravity) into ONE chosen profile.
//!
//! Raw API keys never cross IPC: `discover_host_provider_configs` returns only
//! redacted previews, and `import_host_provider_configs` re-reads selected
//! entries on the backend directly into the target profile's vault.

use anclav_app::{DiscoveredHostConfig, import_host_configs, preview_host_configs};
use anclav_domain::EndpointKind;
use anclav_store_fs::FsHostProviderDiscoverer;
use serde::Serialize;
use crate::AppHandle;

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

fn filter_host_config_rows(
    found: Vec<DiscoveredHostConfig>,
    harness: Option<&str>,
) -> Vec<DiscoveredHostConfigRow> {
    found
        .into_iter()
        .filter(|c| c.matches_harness(harness))
        .map(DiscoveredHostConfigRow::from)
        .collect()
}

fn host_provider_discoverer_for(
    win_home: Option<std::path::PathBuf>,
    win_appdata: Option<std::path::PathBuf>,
) -> FsHostProviderDiscoverer {
    match win_home {
        Some(home) => {
            let discoverer = FsHostProviderDiscoverer::new(home);
            match win_appdata {
                Some(appdata) => discoverer.with_config_dir(appdata),
                None => discoverer,
            }
        }
        None => FsHostProviderDiscoverer::for_current_user(),
    }
}

fn host_provider_discoverer() -> FsHostProviderDiscoverer {
    host_provider_discoverer_for(crate::core::win_home_dir(), crate::core::win_appdata_dir())
}

/// Scans this computer read-only when the user explicitly clicks
/// «Import from this computer…», returning strictly redacted previews.
/// When `harness` is `Some(id)`, restricts results to that canonical harness id.
#[tauri::command]
pub async fn discover_host_provider_configs(
    app: AppHandle,
    harness: Option<String>,
) -> CommandResult<Vec<DiscoveredHostConfigRow>> {
    off_main::run(app, move |_, _| {
        let discoverer = host_provider_discoverer();
        let found = preview_host_configs(&discoverer)?;
        Ok(filter_host_config_rows(found, harness.as_deref()))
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
        let discoverer = host_provider_discoverer();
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

#[cfg(test)]
mod tests {
    use anclav_app::HostConfigDestination;

    use super::*;

    fn sample(id: &str, harness: &str) -> DiscoveredHostConfig {
        DiscoveredHostConfig {
            id: id.to_owned(),
            source: harness.to_owned(),
            harness: harness.to_owned(),
            label: "Sample".to_owned(),
            destination: HostConfigDestination::ProviderKey,
            kind: None,
            base_url: None,
            models: vec!["m1".to_owned()],
            has_api_key: true,
            hints: vec!["HINT".to_owned()],
        }
    }

    #[test]
    fn filters_rows_by_optional_harness_and_serializes_expected_json_fields() {
        let all = vec![
            sample("opencode:a", "opencode"),
            sample("cursor:api-key", "cursor"),
            sample("copilot:github", "copilot"),
        ];
        assert_eq!(filter_host_config_rows(all.clone(), None).len(), 3);
        assert_eq!(filter_host_config_rows(all.clone(), Some("  ")).len(), 3);

        let only_cursor = filter_host_config_rows(all, Some("cursor"));
        assert_eq!(only_cursor.len(), 1);
        assert_eq!(only_cursor[0].harness, "cursor");

        let json = serde_json::to_value(&only_cursor[0]).unwrap();
        let obj = json.as_object().unwrap();
        for key in [
            "id",
            "source",
            "harness",
            "label",
            "destination",
            "kind",
            "baseUrl",
            "models",
            "hasApiKey",
            "hints",
        ] {
            assert!(obj.contains_key(key), "missing JSON key {key}");
        }
        assert_eq!(obj.len(), 10);
        assert_eq!(obj["harness"], "cursor");
        assert_eq!(obj["hasApiKey"], true);
    }

    #[test]
    fn windows_appdata_dir_is_scanned_alongside_win_home() {
        let tmp = tempfile::tempdir().unwrap();
        let win_home = tmp.path().join("home");
        let appdata = tmp.path().join("appdata");
        std::fs::create_dir_all(&win_home).unwrap();
        std::fs::create_dir_all(appdata.join("cursor")).unwrap();
        std::fs::write(
            appdata.join("cursor/cli-config.json"),
            r#"{"apiKey":"sk-win-appdata-test-key-12345"}"#,
        )
        .unwrap();

        let discoverer = host_provider_discoverer_for(Some(win_home), Some(appdata));
        let found = preview_host_configs(&discoverer).unwrap();
        assert!(
            found.iter().any(|c| c.id == "cursor:api-key" && c.has_api_key),
            "expected cursor config from APPDATA, got {found:?}"
        );
    }
}
