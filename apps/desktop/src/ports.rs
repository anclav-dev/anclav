//! Desktop IPC commands for the one-way host port bridge and pinned ports (ADR 0023).

use std::process::Command;

use anclav_app::RuntimeStatus;
use anclav_domain::{PortStatus, Profile, merge_ports};
use serde::Serialize;
use tauri::AppHandle;

use crate::error::{CommandError, CommandResult};
use crate::off_main;
use crate::profile_rows::Scope;
use crate::views;

/// One server row shown on Profile Overview (`web/src/shared/api-types-ports.ts`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortView {
    pub guest_port: u16,
    pub process: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host_port: Option<u16>,
    pub pinned: bool,
    pub listening: bool,
}

impl From<PortStatus> for PortView {
    fn from(s: PortStatus) -> Self {
        Self {
            guest_port: s.guest_port,
            process: s.process,
            host_port: s.host_port,
            pinned: s.pinned,
            listening: s.listening,
        }
    }
}

/// Live detected/forwarded ports merged with the profile's saved `pinned_ports`.
/// Always empty for remote server profiles (ADR 0023 covers local machines only).
pub fn views(profile: &Profile, status: &RuntimeStatus) -> Vec<PortView> {
    if !profile.location.is_local() && !profile.is_direct_host() {
        return Vec::new();
    }
    let live = match status {
        RuntimeStatus::Running { ports, .. } => ports.as_slice(),
        RuntimeStatus::Stopped { .. } => &[],
    };
    merge_ports(live, &profile.pinned_ports)
        .into_iter()
        .map(PortView::from)
        .collect()
}

/// Builds the strictly local loopback HTTP URL opened in this computer's browser.
pub fn localhost_url(host_port: u16) -> String {
    format!("http://127.0.0.1:{host_port}")
}

fn open_in_host_browser(host_port: u16) -> CommandResult<()> {
    let url = localhost_url(host_port);
    #[cfg(target_os = "macos")]
    let status = Command::new("/usr/bin/open").arg(&url).status()?;
    #[cfg(not(target_os = "macos"))]
    let status = Command::new("xdg-open").arg(&url).status()?;
    if !status.success() {
        return Err(CommandError::failed(format!("failed to open {url}")));
    }
    Ok(())
}

/// Opens a one-way `127.0.0.1` bridge to `guest_port` and returns the host port bound.
#[tauri::command]
pub async fn port_open(app: AppHandle, id: String, guest_port: u16) -> CommandResult<u16> {
    off_main::run(app, move |app, shared| {
        let pid = views::profile_id(&id)?;
        let host_port = shared.core.machines().port_open(&pid, guest_port)?;
        shared
            .machines
            .publish(app, &shared.core, &Scope::one(pid.as_str()));
        Ok(host_port)
    })
    .await
}

/// Ensures `guest_port` is bridged on `127.0.0.1` and opens `http://127.0.0.1:{host_port}`
/// in this computer's default browser.
#[tauri::command]
pub async fn open_forwarded_port(app: AppHandle, id: String, guest_port: u16) -> CommandResult<u16> {
    off_main::run(app, move |app, shared| {
        let pid = views::profile_id(&id)?;
        let host_port = shared.core.machines().port_open(&pid, guest_port)?;
        shared
            .machines
            .publish(app, &shared.core, &Scope::one(pid.as_str()));
        open_in_host_browser(host_port)?;
        Ok(host_port)
    })
    .await
}

/// Closes an active `127.0.0.1` bridge for `guest_port`.
#[tauri::command]
pub async fn port_close(app: AppHandle, id: String, guest_port: u16) -> CommandResult<()> {
    off_main::run(app, move |app, shared| {
        let pid = views::profile_id(&id)?;
        shared.core.machines().port_close(&pid, guest_port)?;
        shared
            .machines
            .publish(app, &shared.core, &Scope::one(pid.as_str()));
        Ok(())
    })
    .await
}

/// Pins or unpins `guest_port` on a local profile and pushes the change live if running.
#[tauri::command]
pub async fn set_port_pinned(
    app: AppHandle,
    id: String,
    guest_port: u16,
    pinned: bool,
) -> CommandResult<Vec<PortView>> {
    off_main::run(app, move |app, shared| {
        let pid = views::profile_id(&id)?;
        let profile =
            shared
                .core
                .profile_service()
                .set_port_pinned(&pid, guest_port, pinned, &shared.core.runtime)?;
        let status = shared.core.machines().status(&pid)?;
        shared
            .machines
            .publish(app, &shared.core, &Scope::one(pid.as_str()));
        Ok(views(&profile, &status))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use anclav_app::{MachinePhase, MachineReach};
    use anclav_domain::{Location, ServerId};

    #[test]
    fn views_merge_live_and_pinned_for_local_profiles_only() {
        let mut profile = views::tests::profile("work");
        profile.pinned_ports = vec![3000, 5173];
        let running = RuntimeStatus::Running {
            phase: MachinePhase::Ready,
            applied_revision: Some(1),
            error: None,
            exit: None,
            identity: None,
            network: None,
            projects: vec![],
            browser: None,
            install: None,
            outdated: false,
            memory_given_back: 0,
            reach: MachineReach::Local,
            idle: None,
            ports: vec![
                PortStatus {
                    guest_port: 3000,
                    process: "node".into(),
                    host_port: Some(3000),
                    pinned: true,
                    listening: true,
                },
                PortStatus {
                    guest_port: 8000,
                    process: "python3".into(),
                    host_port: None,
                    pinned: false,
                    listening: true,
                },
            ],
        };
        assert_eq!(
            views(&profile, &running),
            vec![
                PortView {
                    guest_port: 3000,
                    process: "node".into(),
                    host_port: Some(3000),
                    pinned: true,
                    listening: true,
                },
                PortView {
                    guest_port: 5173,
                    process: String::new(),
                    host_port: None,
                    pinned: true,
                    listening: false,
                },
                PortView {
                    guest_port: 8000,
                    process: "python3".into(),
                    host_port: None,
                    pinned: false,
                    listening: true,
                },
            ]
        );
        profile.location = Location::Server(ServerId::try_from("0123456789abcdef").unwrap());
        assert!(views(&profile, &running).is_empty());
        assert_eq!(localhost_url(5173), "http://127.0.0.1:5173");
    }
}
