//! Resolution, permission side-effects, and OS alert dispatch for live
//! computer-tool asks (`computer_tools_asks.rs`, ADR 0038).

use std::collections::BTreeSet;

use anclav_app::ProfileStore;
use anclav_domain::{
    Answer, CustomTool, Grant, Isolation, PermissionsState, Profile, ProfileId, ToolAsk, ToolAskKind,
    profile_subject, tool_capability,
};
use anclav_host_build::FoundTool;
use anclav_store_fs::ToolAskAlert;
use crate::AppHandle;

use crate::Shared;
use crate::computer_tools::{ToolsCache, isolation_for, push_tools_if_running};
use crate::core::Core;
use crate::error::CommandResult;

pub(crate) fn resolve_enable_tool_id(
    discovered: &[FoundTool],
    custom: &[CustomTool],
    ask: &ToolAsk,
) -> Option<String> {
    if discovered.iter().any(|t| t.id == ask.tool_id) || custom.iter().any(|t| t.id == ask.tool_id) {
        return Some(ask.tool_id.clone());
    }
    if let Some(t) = discovered.iter().find(|t| t.name == ask.tool_name) {
        return Some(t.id.clone());
    }
    if let Some(t) = custom.iter().find(|t| t.name == ask.tool_name) {
        return Some(t.id.clone());
    }
    discovered
        .iter()
        .find(|t| t.name.eq_ignore_ascii_case(&ask.tool_name))
        .map(|t| t.id.clone())
        .or_else(|| {
            custom
                .iter()
                .find(|t| t.name.eq_ignore_ascii_case(&ask.tool_name))
                .map(|t| t.id.clone())
        })
}

/// Splits collected open asks into `(kept, rejected)` where `rejected` holds
/// `(profile_id, ask_id)` pairs for [`ToolAskKind::Enable`] asks whose tool is
/// not installed or configured as a custom tool on this computer.
pub(crate) fn partition_resolvable_asks(
    asks: Vec<(ProfileId, ToolAsk)>,
    discovered: &[FoundTool],
    perms: Option<&PermissionsState>,
) -> (Vec<ToolAsk>, Vec<(ProfileId, String)>) {
    let mut kept = Vec::with_capacity(asks.len());
    let mut rejected = Vec::new();
    for (pid, ask) in asks {
        if ask.kind == ToolAskKind::Enable {
            let resolvable = perms.is_none_or(|state| {
                let subject = profile_subject(pid.as_str());
                resolve_enable_tool_id(discovered, state.custom_tools(&subject), &ask).is_some()
            });
            if !resolvable {
                rejected.push((pid, ask.id));
                continue;
            }
        }
        kept.push(ask);
    }
    (kept, rejected)
}

/// Applies desktop-side permission/trust updates for an answered ask and returns
/// the effective [`Answer`] to deliver to the VMM (downgrading unresolvable
/// [`ToolAskKind::Enable`] asks to [`Answer::Deny`]).
pub(crate) fn apply_ask_side_effects(
    core: &Core,
    cache: &ToolsCache,
    profile: &Profile,
    ask: &ToolAsk,
    answer: Answer,
) -> CommandResult<Answer> {
    let subject = profile_subject(profile.id.as_str());
    match (ask.kind, answer) {
        (ToolAskKind::Enable, Answer::Always | Answer::Once) => {
            let snap = cache.get_or_discover();
            let current = core.permissions.load()?;
            let Some(resolved_id) = resolve_enable_tool_id(&snap.tools, current.custom_tools(&subject), ask)
            else {
                return Ok(Answer::Deny);
            };
            let state = core.permissions.update(|st| {
                let cap = tool_capability(&resolved_id);
                let mut perm = st.get(&subject, &cap);
                perm.enabled = true;
                st.set(&subject, &cap, perm);
                st.clone()
            })?;
            push_tools_if_running(core, profile, &snap.tools, &state);
        }
        (ToolAskKind::Run, Answer::Always) if ask.longest == Some(Grant::Always) => {
            let snap = cache.get_or_discover();
            if isolation_for(snap.cage, profile.host_build_mode) == Isolation::Caged {
                core.permissions.update(|st| {
                    let cap = tool_capability(&ask.tool_id);
                    let mut perm = st.get(&subject, &cap);
                    perm.grant = Grant::Always;
                    st.set(&subject, &cap, perm);
                })?;
                cache.clear_session_grant(profile.id.as_str(), &ask.tool_id);
                if ask.changed_scripts.as_ref().is_some_and(|s| !s.is_empty())
                    && let Some(project) = ask.project.as_deref()
                    && let Some(expected_digest) = ask.scripts_digest.as_deref()
                {
                    crate::host_build::approve_scripts_matching(core, profile, project, expected_digest);
                }
            }
        }
        (ToolAskKind::Run, Answer::Session)
            if matches!(ask.longest, Some(Grant::Session | Grant::Always)) =>
        {
            cache.set_session_grant(profile.id.as_str(), &ask.tool_id);
        }
        _ => {}
    }
    Ok(answer)
}

fn profile_name_for(core: &Core, profile_id: &str) -> String {
    ProfileId::try_from(profile_id)
        .ok()
        .and_then(|pid| core.profiles.load(&pid).ok().flatten())
        .map_or_else(|| profile_id.to_owned(), |p| p.name)
}

/// Dispatches OS notifications and/or focuses the main window for newly arrived
/// open asks according to the global `tool_ask_alert` setting.
pub(crate) fn alert_new_asks(
    app: &AppHandle,
    shared: &Shared,
    all_open: &[ToolAsk],
    candidates: &[&ToolAsk],
) {
    let open_ids: BTreeSet<&str> = all_open.iter().map(|a| a.id.as_str()).collect();
    let fresh = shared.computer_tools.claim_unalerted_asks(&open_ids, candidates);
    if fresh.is_empty() {
        return;
    }
    let mode = shared
        .core
        .settings()
        .map_or(ToolAskAlert::Notify, |s| s.tool_ask_alert);
    if matches!(mode, ToolAskAlert::Notify | ToolAskAlert::Both) {
        for ask in &fresh {
            let profile_name = profile_name_for(&shared.core, &ask.profile_id);
            shared
                .notifier
                .on_tool_ask(&ask.id, &profile_name, &ask.tool_name, ask.kind);
        }
    }
    if matches!(mode, ToolAskAlert::Focus | ToolAskAlert::Both) {
        crate::window::show_main(app);
    }
}
