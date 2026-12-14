//! The profile's «Journal» section (ADR 0025): the agents' requests to the model
//! APIs as the running machine (or its kept file) has them, one with its bodies,
//! clearing it, and its two settings. Asked by the page every 2 s while the
//! section is shown, never on a timer of the app's. Only redacted text reaches
//! the page: the VMM redacts before it keeps anything.

use anclav_domain::{JournalEntry, JournalRow, JournalSettings};
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::error::CommandResult;
use crate::off_main;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalView {
    pub settings: SettingsArg,
    /// The exit is a tunnel: nothing is read.
    pub tunnel: bool,
    pub running: bool,
    pub reading: bool,
    pub rows: Vec<RowView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RowView {
    pub id: u64,
    pub at_ms: u64,
    pub duration_ms: u64,
    pub tool: String,
    pub provider: String,
    pub host: String,
    pub method: String,
    pub path: String,
    pub model: Option<String>,
    pub input: Option<u64>,
    pub output: Option<u64>,
    pub cache_read: Option<u64>,
    pub cache_write: Option<u64>,
    /// `done`, `broken`, `upgraded`, `passed`, `refused`.
    pub outcome: String,
    pub status: Option<u16>,
    pub stream: bool,
    pub stop: Option<String>,
    pub note: Option<String>,
    pub sent: u64,
    pub received: u64,
}

fn outcome(o: anclav_domain::Outcome) -> String {
    serde_json::to_value(o)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn row(r: JournalRow) -> RowView {
    RowView {
        id: r.id,
        at_ms: r.at_ms,
        duration_ms: r.duration_ms,
        tool: r.tool,
        provider: r.provider,
        host: r.host,
        method: r.method,
        path: r.path,
        model: r.model,
        input: r.usage.input,
        output: r.usage.output,
        cache_read: r.usage.cache_read,
        cache_write: r.usage.cache_write,
        outcome: outcome(r.outcome),
        status: r.status,
        stream: r.stream,
        stop: r.stop,
        note: r.note,
        sent: r.sent,
        received: r.received,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BodyView {
    pub headers: Vec<(String, String)>,
    pub text: String,
    pub json: bool,
    pub cut: bool,
    pub events: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryView {
    pub row: RowView,
    pub request: BodyView,
    pub response: BodyView,
}

fn body(b: anclav_domain::JournalBody) -> BodyView {
    BodyView {
        headers: b.headers,
        text: b.text,
        json: b.json,
        cut: b.cut,
        events: b.events,
    }
}

fn entry(e: JournalEntry) -> EntryView {
    EntryView {
        row: row(e.row),
        request: body(e.request),
        response: body(e.response),
    }
}

/// The rows after `after` (0: all), with the settings and the machine's state.
#[tauri::command]
pub async fn journal_rows(app: AppHandle, id: String, after: u64) -> CommandResult<JournalView> {
    off_main::run(app, move |_, shared| {
        let profile = shared.core.profile(&id)?;
        let v = shared.core.journal().page(&profile.id, after)?;
        Ok(JournalView {
            settings: SettingsArg {
                on: v.settings.on,
                keep: v.settings.keep,
            },
            tunnel: v.tunnel,
            running: v.page.running,
            reading: v.page.reading,
            rows: v.page.rows.into_iter().map(row).collect(),
        })
    })
    .await
}

/// One row with its request and answer; none when it is gone.
#[tauri::command]
pub async fn journal_entry(app: AppHandle, id: String, row: u64) -> CommandResult<Option<EntryView>> {
    off_main::run(app, move |_, shared| {
        let profile = shared.core.profile(&id)?;
        Ok(shared.core.journal().entry(&profile.id, row)?.map(entry))
    })
    .await
}

#[tauri::command]
pub async fn journal_clear(app: AppHandle, id: String) -> CommandResult<()> {
    off_main::run(app, move |_, shared| {
        let profile = shared.core.profile(&id)?;
        Ok(shared.core.journal().clear(&profile.id)?)
    })
    .await
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsArg {
    pub on: bool,
    pub keep: bool,
}

/// The journal's settings from the next start on.
#[tauri::command]
pub async fn journal_settings(app: AppHandle, id: String, settings: SettingsArg) -> CommandResult<()> {
    off_main::run(app, move |_, shared| {
        let profile = shared.core.profile(&id)?;
        let s = JournalSettings {
            on: settings.on,
            keep: settings.keep,
        };
        Ok(shared.core.journal().set(&profile.id, s)?)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outcomes_reach_the_page_as_their_codes() {
        assert_eq!(outcome(anclav_domain::Outcome::Passed), "passed");
        assert_eq!(outcome(anclav_domain::Outcome::Broken), "broken");
    }
}
