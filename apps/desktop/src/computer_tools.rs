//! Desktop IPC commands for discovering, enabling, granting, and customizing
//! «Computer tools» (ADR 0038).

use std::path::{Path, PathBuf};

use anclav_app::{AdapterError, MachineRuntime};
use anclav_domain::{
    CustomTool, CustomToolError, CustomToolKind, Grant, Permission, profile_subject, tool_capability,
};
use anclav_host_build::{SCRATCH_BASE, ToolSetId, check_tool_root, custom_tool};
use crate::AppHandle;

pub use crate::computer_tools_cache::{ComputerToolsStatusView, ToolsCache};
pub(crate) use crate::computer_tools_cache::{
    find_profile, is_running_profile, isolation_for, plan_tools_for_profile, push_tools_if_running,
    status_view, to_tool_kind,
};
use crate::core::Core;
use crate::dialogs;
use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;

pub(crate) fn forget_profile_permissions(core: &Core, id: &anclav_domain::ProfileId) {
    let _ = core.permissions.forget_subject(&profile_subject(id.as_str()));
}

fn set_enabled_in_core(
    core: &Core,
    cache: &ToolsCache,
    profile_id: &str,
    tool_id: &str,
    enabled: bool,
) -> CommandResult<ComputerToolsStatusView> {
    if tool_id.trim().is_empty() {
        return Err(CommandError::new(Code::HostBuildTool).with("tool", tool_id));
    }
    let profile = find_profile(core, profile_id)?;
    let snap = cache.get_or_discover();
    let subject = profile_subject(profile.id.as_str());
    let state = core.permissions.update(|st| {
        let cap = tool_capability(tool_id);
        let mut perm = st.get(&subject, &cap);
        perm.enabled = enabled;
        st.set(&subject, &cap, perm);
        st.clone()
    })?;
    push_tools_if_running(core, &profile, &snap.tools, &state);
    status_view(core, cache, &profile, &snap)
}

fn set_set_enabled_in_core(
    core: &Core,
    cache: &ToolsCache,
    profile_id: &str,
    set_id: ToolSetId,
    enabled: bool,
) -> CommandResult<ComputerToolsStatusView> {
    let profile = find_profile(core, profile_id)?;
    let snap = cache.get_or_discover();
    let subject = profile_subject(profile.id.as_str());
    let discovered_ids: Vec<String> = snap
        .tools
        .iter()
        .filter(|t| t.set == set_id)
        .map(|t| t.id.clone())
        .collect();
    let state = core.permissions.update(|st| {
        let ids: Vec<String> = if set_id == ToolSetId::Custom {
            st.custom_tools(&subject).iter().map(|t| t.id.clone()).collect()
        } else {
            discovered_ids.clone()
        };
        for id in ids {
            let cap = tool_capability(&id);
            let mut perm = st.get(&subject, &cap);
            perm.enabled = enabled;
            st.set(&subject, &cap, perm);
        }
        st.clone()
    })?;
    push_tools_if_running(core, &profile, &snap.tools, &state);
    status_view(core, cache, &profile, &snap)
}

fn set_grant_in_core(
    core: &Core,
    cache: &ToolsCache,
    profile_id: &str,
    tool_id: &str,
    grant: Grant,
) -> CommandResult<ComputerToolsStatusView> {
    if tool_id.trim().is_empty() {
        return Err(CommandError::new(Code::HostBuildTool).with("tool", tool_id));
    }
    let profile = find_profile(core, profile_id)?;
    let snap = cache.get_or_discover();
    let isolation = isolation_for(snap.cage, profile.host_build_mode);
    let effective = isolation.cap(grant);
    let disk_grant = match effective {
        Grant::Always => Grant::Always,
        Grant::Ask | Grant::Session => Grant::Ask,
    };
    let subject = profile_subject(profile.id.as_str());
    core.permissions.update(|st| {
        let cap = tool_capability(tool_id);
        let mut perm = st.get(&subject, &cap);
        perm.grant = disk_grant;
        st.set(&subject, &cap, perm);
    })?;
    if is_running_profile(core, &profile) {
        match core.runtime.set_tool_grant(&profile.id, tool_id, effective) {
            Ok(()) if effective == Grant::Session => cache.set_session_grant(profile.id.as_str(), tool_id),
            Ok(()) => cache.clear_session_grant(profile.id.as_str(), tool_id),
            Err(e) => {
                let _ = crate::app_log::append(&core.layout.app_log(), "set tool grant", &e.to_string());
                cache.clear_session_grant(profile.id.as_str(), tool_id);
            }
        }
    } else {
        cache.clear_session_grant(profile.id.as_str(), tool_id);
    }
    status_view(core, cache, &profile, &snap)
}

fn map_custom_tool_err(err: CustomToolError, raw_name: &str) -> CommandError {
    match err {
        CustomToolError::InvalidName => CommandError::new(Code::HostBuildTool).with("tool", raw_name.trim()),
        CustomToolError::InvalidPath | CustomToolError::InvalidId | CustomToolError::TooMany => {
            CommandError::failed(err)
        }
    }
}

fn add_custom_in_core(
    core: &Core,
    cache: &ToolsCache,
    profile_id: &str,
    kind: CustomToolKind,
    path: &str,
    name: &str,
) -> CommandResult<ComputerToolsStatusView> {
    let host_home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|h| std::fs::canonicalize(&h).unwrap_or(h))
        .ok_or_else(|| CommandError::new(Code::HostBuildTool).with("tool", name.trim()))?;
    add_custom_in_core_with_home(core, cache, profile_id, kind, path, name, &host_home)
}

fn add_custom_in_core_with_home(
    core: &Core,
    cache: &ToolsCache,
    profile_id: &str,
    kind: CustomToolKind,
    path: &str,
    name: &str,
    host_home: &Path,
) -> CommandResult<ComputerToolsStatusView> {
    let profile = find_profile(core, profile_id)?;
    let raw = CustomTool::new(kind, name, path).map_err(|e| map_custom_tool_err(e, name))?;
    let host_path = Path::new(&raw.path);
    let meta = std::fs::symlink_metadata(host_path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            CommandError::new(Code::Missing).with("path", &raw.path)
        } else {
            CommandError::new(Code::HostBuildTool).with("tool", &raw.name)
        }
    })?;
    if meta.file_type().is_symlink() {
        return Err(CommandError::new(Code::HostBuildTool).with("tool", &raw.name));
    }
    let real = std::fs::canonicalize(host_path)
        .map_err(|_| CommandError::new(Code::Missing).with("path", &raw.path))?;
    if matches!(kind, CustomToolKind::Library | CustomToolKind::Sdk) && !real.is_dir() {
        return Err(CommandError::new(Code::NotAFolder).with("path", &raw.path));
    }
    let Some(real_str) = real.to_str() else {
        return Err(CommandError::new(Code::HostBuildTool).with("tool", &raw.name));
    };
    let tool = CustomTool::new(kind, &raw.name, real_str).map_err(|e| map_custom_tool_err(e, &raw.name))?;
    let found = custom_tool(to_tool_kind(kind), &real, &tool.name)
        .ok_or_else(|| CommandError::new(Code::HostBuildTool).with("tool", &tool.name))?;
    let scratch = Path::new(SCRATCH_BASE);
    check_tool_root(&real, host_home, Some(core.layout.home()), scratch)
        .map_err(|_| CommandError::new(Code::HostBuildTool).with("tool", &tool.name))?;
    check_tool_root(&found.read_root, host_home, Some(core.layout.home()), scratch)
        .map_err(|_| CommandError::new(Code::HostBuildTool).with("tool", &tool.name))?;
    let snap = cache.get_or_discover();
    let subject = profile_subject(profile.id.as_str());
    let updated = core.permissions.try_update(|st| {
        if st
            .custom_tools(&subject)
            .iter()
            .any(|existing| existing.id == tool.id)
        {
            return Ok(None);
        }
        st.add_custom_tool(&subject, tool.clone())
            .map_err(AdapterError::from)?;
        st.set(
            &subject,
            &tool_capability(&tool.id),
            Permission {
                enabled: true,
                grant: Grant::Ask,
            },
        );
        Ok(Some(st.clone()))
    })?;
    let Some(state) = updated else {
        return Err(CommandError::new(Code::HostBuildTool).with("tool", &tool.name));
    };
    push_tools_if_running(core, &profile, &snap.tools, &state);
    status_view(core, cache, &profile, &snap)
}

fn remove_custom_in_core(
    core: &Core,
    cache: &ToolsCache,
    profile_id: &str,
    tool_id: &str,
) -> CommandResult<ComputerToolsStatusView> {
    let profile = find_profile(core, profile_id)?;
    let snap = cache.get_or_discover();
    let subject = profile_subject(profile.id.as_str());
    let _ = core.permissions.remove_custom_tool(&subject, tool_id)?;
    cache.clear_session_grant(profile.id.as_str(), tool_id);
    let state = core.permissions.load()?;
    push_tools_if_running(core, &profile, &snap.tools, &state);
    status_view(core, cache, &profile, &snap)
}

#[tauri::command]
pub async fn computer_tools(app: AppHandle, profile_id: String) -> CommandResult<ComputerToolsStatusView> {
    off_main::run(app, move |_, shared| {
        let profile = find_profile(&shared.core, &profile_id)?;
        let snap = shared.computer_tools.get_or_discover();
        status_view(&shared.core, &shared.computer_tools, &profile, &snap)
    })
    .await
}

#[tauri::command]
pub async fn rescan_computer_tools(
    app: AppHandle,
    profile_id: String,
) -> CommandResult<ComputerToolsStatusView> {
    off_main::run(app, move |_, shared| {
        let profile = find_profile(&shared.core, &profile_id)?;
        let snap = shared.computer_tools.rescan();
        status_view(&shared.core, &shared.computer_tools, &profile, &snap)
    })
    .await
}

#[tauri::command]
pub async fn set_tool_enabled(
    app: AppHandle,
    profile_id: String,
    tool_id: String,
    enabled: bool,
) -> CommandResult<ComputerToolsStatusView> {
    off_main::run(app, move |_, shared| {
        set_enabled_in_core(
            &shared.core,
            &shared.computer_tools,
            &profile_id,
            &tool_id,
            enabled,
        )
    })
    .await
}

#[tauri::command]
pub async fn set_tool_set_enabled(
    app: AppHandle,
    profile_id: String,
    set_id: ToolSetId,
    enabled: bool,
) -> CommandResult<ComputerToolsStatusView> {
    off_main::run(app, move |_, shared| {
        set_set_enabled_in_core(&shared.core, &shared.computer_tools, &profile_id, set_id, enabled)
    })
    .await
}

#[tauri::command]
pub async fn set_tool_grant(
    app: AppHandle,
    profile_id: String,
    tool_id: String,
    grant: Grant,
) -> CommandResult<ComputerToolsStatusView> {
    off_main::run(app, move |_, shared| {
        set_grant_in_core(&shared.core, &shared.computer_tools, &profile_id, &tool_id, grant)
    })
    .await
}

#[tauri::command]
pub async fn choose_custom_tool_path(app: AppHandle, kind: CustomToolKind) -> CommandResult<Option<String>> {
    let picked = match kind {
        CustomToolKind::Program => dialogs::pick_file(&app, "Choose program", &[]).await,
        CustomToolKind::Library => dialogs::pick_folder(&app, "Choose library folder").await,
        CustomToolKind::Sdk => dialogs::pick_folder(&app, "Choose SDK folder").await,
    };
    Ok(picked.map(|p| p.to_string_lossy().into_owned()))
}

#[tauri::command]
pub async fn add_custom_tool(
    app: AppHandle,
    profile_id: String,
    kind: CustomToolKind,
    path: String,
    name: String,
) -> CommandResult<ComputerToolsStatusView> {
    off_main::run(app, move |_, shared| {
        add_custom_in_core(
            &shared.core,
            &shared.computer_tools,
            &profile_id,
            kind,
            &path,
            &name,
        )
    })
    .await
}

#[tauri::command]
pub async fn remove_custom_tool(
    app: AppHandle,
    profile_id: String,
    tool_id: String,
) -> CommandResult<ComputerToolsStatusView> {
    off_main::run(app, move |_, shared| {
        remove_custom_in_core(&shared.core, &shared.computer_tools, &profile_id, &tool_id)
    })
    .await
}

#[cfg(test)]
#[path = "computer_tools_tests.rs"]
mod tests;
