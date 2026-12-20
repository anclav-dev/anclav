//! Live tool asks, tool runs journal, and `follow.rs` synchronization for
//! «Computer tools» (ADR 0038).

use std::collections::{BTreeMap, BTreeSet};

use anclav_app::{AppError, MachineRuntime, ProfileStore, RuntimeStatus};
use anclav_domain::{
    Answer, KEPT_EVENTS, MachineEvent, Profile, ProfileId, ToolAsk, ToolAskKind, ToolRun, ToolRunRecord,
    tool_runs_from_events,
};
use tauri::Emitter;
use crate::AppHandle;

use crate::Shared;
use crate::computer_tools::{ToolsCache, find_profile, is_running_profile};
use crate::computer_tools_ask_alerts::alert_new_asks;
pub(crate) use crate::computer_tools_ask_alerts::{apply_ask_side_effects, partition_resolvable_asks};
use crate::core::Core;
use crate::error::CommandResult;
use crate::off_main;

/// Emitted to the main window and tray popover whenever open tool asks change.
pub const TOOL_ASKS_EVENT: &str = "tool-asks";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SeenSeq {
    pid: Option<u32>,
    asks: u32,
    runs: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct SyncDelta {
    pub(crate) asks_changed: bool,
    pub(crate) clear_session_grants: bool,
}

/// Tracks per-profile VMM PID, `tool_asks_seq`/`tool_runs_seq` counters, and
/// open ask IDs in `follow.rs`.
#[derive(Debug, Default)]
pub struct ToolSyncTracker {
    seen: BTreeMap<String, SeenSeq>,
    seen_ask_ids: BTreeSet<String>,
}

impl ToolSyncTracker {
    /// Checks all profiles (local and server), drains newly completed runs into
    /// `core.events` (retrying on transient errors), clears session grants on
    /// stop or restart, and emits [`TOOL_ASKS_EVENT`] to the main window without
    /// raising it.
    pub fn sync(&mut self, app: &AppHandle, shared: &Shared, only: Option<&[String]>) {
        let core = &shared.core;
        let mut asks_changed = false;
        let candidates: Vec<(String, Option<Profile>)> = if let Some(ids) = only {
            ids.iter()
                .map(|id| {
                    let profile = ProfileId::try_from(id.as_str())
                        .ok()
                        .and_then(|p| core.profiles.load(&p).ok().flatten());
                    (id.clone(), profile)
                })
                .collect()
        } else {
            let all: Vec<(String, Option<Profile>)> = core
                .profiles
                .list()
                .unwrap_or_default()
                .into_iter()
                .map(|p| (p.id.to_string(), Some(p)))
                .collect();
            let live: BTreeSet<&str> = all.iter().map(|(id, _)| id.as_str()).collect();
            let gone: Vec<String> = self
                .seen
                .keys()
                .filter(|id| !live.contains(id.as_str()))
                .cloned()
                .collect();
            for id in gone {
                let delta = self.observe_stopped(&id);
                if delta.clear_session_grants {
                    shared.computer_tools.clear_profile_session_grants(&id);
                }
                asks_changed |= delta.asks_changed;
            }
            all
        };

        for (id_str, profile_opt) in candidates {
            let delta = match profile_opt {
                Some(profile) if profile.location.is_local() => {
                    let status = core.runtime.local().reported_status(&profile.id).ok();
                    if let Some(RuntimeStatus::Running {
                        tool_asks_seq,
                        tool_runs_seq,
                        ..
                    }) = status
                    {
                        let vmm_pid = core.runtime.local().watch_points(&profile.id).process;
                        self.observe_running(&id_str, vmm_pid, tool_asks_seq, tool_runs_seq, || {
                            drain_and_record_runs(app, core, &profile)
                        })
                    } else {
                        self.observe_stopped(&id_str)
                    }
                }
                Some(profile) if is_running_profile(core, &profile) => {
                    let (inst, asks_seq, runs_seq) = core
                        .runtime
                        .server()
                        .bridge_snapshot(&profile.id)
                        .unwrap_or((0, 0, 0));
                    self.observe_running(&id_str, Some(inst), asks_seq, runs_seq, || {
                        drain_and_record_runs(app, core, &profile)
                    })
                }
                _ => self.observe_stopped(&id_str),
            };
            if delta.clear_session_grants {
                shared.computer_tools.clear_profile_session_grants(&id_str);
            }
            asks_changed |= delta.asks_changed;
        }

        if asks_changed {
            let asks = emit_tool_asks(app, shared);
            let fresh = self.take_new_asks(&asks);
            alert_new_asks(app, shared, &asks, &fresh);
        }
    }

    /// Returns asks whose IDs were not open on the previous sync and updates
    /// `seen_ask_ids` to the currently open IDs so closed IDs do not accumulate.
    pub(crate) fn take_new_asks<'a>(&mut self, asks: &'a [ToolAsk]) -> Vec<&'a ToolAsk> {
        let current: BTreeSet<String> = asks.iter().map(|a| a.id.clone()).collect();
        let fresh = asks
            .iter()
            .filter(|a| !self.seen_ask_ids.contains(&a.id))
            .collect();
        self.seen_ask_ids = current;
        fresh
    }

    pub(crate) fn observe_running(
        &mut self,
        id_str: &str,
        pid: Option<u32>,
        tool_asks_seq: u32,
        tool_runs_seq: u32,
        drain: impl FnOnce() -> bool,
    ) -> SyncDelta {
        let prev = self.seen.get(id_str).copied();
        let restarted = prev.is_some_and(|p| p.pid != pid);
        let delta = SyncDelta {
            asks_changed: restarted || prev.map_or(tool_asks_seq > 0, |p| p.asks != tool_asks_seq),
            clear_session_grants: restarted,
        };
        let prev_runs = if restarted { 0 } else { prev.map_or(0, |p| p.runs) };
        let need_drain = if restarted {
            tool_runs_seq > 0
        } else {
            prev.map_or(tool_runs_seq > 0, |p| p.runs != tool_runs_seq)
        };
        let next_runs = if need_drain && drain() {
            tool_runs_seq
        } else {
            prev_runs
        };
        self.seen.insert(
            id_str.to_owned(),
            SeenSeq {
                pid,
                asks: tool_asks_seq,
                runs: next_runs,
            },
        );
        delta
    }

    pub(crate) fn observe_stopped(&mut self, id_str: &str) -> SyncDelta {
        if self.seen.remove(id_str).is_some() {
            SyncDelta {
                asks_changed: true,
                clear_session_grants: true,
            }
        } else {
            SyncDelta::default()
        }
    }
}

/// Best-effort drains completed runs from a running machine and appends each
/// as [`MachineEvent::tool_ran`] into the profile's ADR 0026 event journal.
pub(crate) fn drain_and_record_runs(app: &AppHandle, core: &Core, profile: &Profile) -> bool {
    if !is_running_profile(core, profile) {
        return false;
    }
    record_drained_runs(app, core, &profile.id)
}

fn record_drained_runs(app: &AppHandle, core: &Core, pid: &ProfileId) -> bool {
    let Ok(runs) = core.runtime.drain_tool_runs(pid) else {
        return false;
    };
    for run in runs {
        let event = MachineEvent::tool_ran(ToolRunRecord {
            tool_name: &run.tool_name,
            project: &run.project,
            args: &run.args,
            duration_ms: run.duration_ms,
            result: run.result,
            allowed_by: run.allowed_by,
        });
        crate::events::record(app, core, pid, event);
    }
    true
}

/// Instant remote bridge sync triggered by `RemoteMachines`' `BridgeObserver`.
pub(crate) fn sync_remote_bridges(app: &AppHandle, shared: &Shared, asks: bool, runs: bool) {
    let core = &shared.core;
    if runs {
        for pid in core.runtime.server().active_bridge_profiles() {
            let _ = record_drained_runs(app, core, &pid);
        }
    }
    if asks {
        let open = emit_tool_asks(app, shared);
        let refs: Vec<&ToolAsk> = open.iter().collect();
        alert_new_asks(app, shared, &open, &refs);
    }
}

/// Aggregates all open asks across running local and server profiles, sorted oldest-first.
/// Any [`ToolAskKind::Enable`] ask whose tool cannot be resolved on this computer is
/// auto-denied immediately and excluded so the UI never shows a dead Enable modal.
pub(crate) fn collect_tool_asks(core: &Core, cache: &ToolsCache) -> Vec<ToolAsk> {
    let mut collected: Vec<(ProfileId, ToolAsk)> = Vec::new();
    for profile in core.profiles.list().unwrap_or_default() {
        if !is_running_profile(core, &profile) {
            continue;
        }
        if let Ok(list) = core.runtime.tool_asks(&profile.id) {
            for ask in list {
                collected.push((profile.id.clone(), ask));
            }
        }
    }
    let has_enable = collected.iter().any(|(_, ask)| ask.kind == ToolAskKind::Enable);
    let mut asks = if has_enable {
        let snap = cache.get_or_discover();
        let perms = core.permissions.load().ok();
        let (kept, rejected) = partition_resolvable_asks(collected, &snap.tools, perms.as_ref());
        for (pid, ask_id) in rejected {
            let _ = core.runtime.answer_tool_ask(&pid, &ask_id, Answer::Deny);
        }
        kept
    } else {
        collected.into_iter().map(|(_, ask)| ask).collect()
    };
    asks.sort_by(|a, b| a.asked_at.cmp(&b.asked_at).then_with(|| a.id.cmp(&b.id)));
    asks
}

/// Emits the current aggregated open asks to the main window and tray popover
/// and updates the menu bar attention badge.
pub(crate) fn emit_tool_asks(app: &AppHandle, shared: &Shared) -> Vec<ToolAsk> {
    let asks = collect_tool_asks(&shared.core, &shared.computer_tools);
    let _ = app.emit_to(crate::window::MAIN, TOOL_ASKS_EVENT, &asks);
    let _ = app.emit_to(crate::tray::LABEL, TOOL_ASKS_EVENT, &asks);
    crate::tray::set_attention(app, asks.len());
    asks
}

pub(crate) fn select_ask_for_profile(profile_id: &str, ask_id: &str, list: Vec<ToolAsk>) -> Option<ToolAsk> {
    list.into_iter()
        .find(|ask| ask.id == ask_id && ask.profile_id == profile_id)
}

fn find_ask_owner(core: &Core, ask_id: &str) -> Option<(Profile, ToolAsk)> {
    for profile in core.profiles.list().unwrap_or_default() {
        if !is_running_profile(core, &profile) {
            continue;
        }
        let Ok(list) = core.runtime.tool_asks(&profile.id) else {
            continue;
        };
        if let Some(ask) = select_ask_for_profile(profile.id.as_str(), ask_id, list) {
            return Some((profile, ask));
        }
    }
    None
}

pub(crate) fn tool_runs_in_core(core: &Core, profile_id: &str) -> CommandResult<Vec<ToolRun>> {
    let profile = find_profile(core, profile_id)?;
    let mut events = core.events.list(&profile.id, KEPT_EVENTS)?;
    // `EventJournal::list` returns newest-first; `tool_runs_from_events` expects oldest-first.
    events.reverse();
    Ok(tool_runs_from_events(&events))
}

#[tauri::command]
pub async fn tool_runs(app: AppHandle, profile_id: String) -> CommandResult<Vec<ToolRun>> {
    off_main::run(app, move |app, shared| {
        let profile = find_profile(&shared.core, &profile_id)?;
        let _ = drain_and_record_runs(app, &shared.core, &profile);
        tool_runs_in_core(&shared.core, &profile_id)
    })
    .await
}

#[tauri::command]
pub async fn tool_asks(app: AppHandle) -> CommandResult<Vec<ToolAsk>> {
    off_main::run(app, move |app, shared| {
        let asks = collect_tool_asks(&shared.core, &shared.computer_tools);
        crate::tray::set_attention(app, asks.len());
        Ok(asks)
    })
    .await
}

#[tauri::command]
pub async fn answer_tool_ask(app: AppHandle, ask_id: String, answer: Answer) -> CommandResult<()> {
    off_main::run(app, move |app, shared| {
        let core = &shared.core;
        if let Some((profile, ask)) = find_ask_owner(core, &ask_id) {
            let effective = apply_ask_side_effects(core, &shared.computer_tools, &profile, &ask, answer)?;
            core.runtime
                .answer_tool_ask(&profile.id, &ask_id, effective)
                .map_err(|e| AppError::at("answer tool ask", e))?;
        }
        let remaining = emit_tool_asks(app, shared);
        shared.computer_tools.prune_alerted_asks(&remaining);
        Ok(())
    })
    .await
}

#[cfg(test)]
#[path = "computer_tools_asks_tests.rs"]
mod tests;
