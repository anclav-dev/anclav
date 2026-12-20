//! Browser stream and agent-browser operations backing `browser.rs` commands.

use std::net::Shutdown;
use std::os::unix::net::UnixStream;

use anclav_app::MachineRuntime;
use anclav_domain::BrowserChange;
use anclav_vmm_client::agent_browser::{AgentBrowserStatus, pause_agent, read_state, resume_agent};
use tauri::ipc::Channel;
use tauri::Manager;
use crate::AppHandle;

use super::ViewEvent;
use crate::Shared;
use crate::bridge::{self, WhenFull};
use crate::error::{CommandError, CommandResult};
use crate::views::profile_id as parse_profile_id;

const READ_CHUNK: usize = 64 * 1024;

pub(super) fn open_view(
    app: &AppHandle,
    shared: &Shared,
    owner: &str,
    id: &str,
    events: Channel,
) -> CommandResult<u64> {
    let pid = parse_profile_id(id)?;
    let socket = shared.core.runtime.view_socket(&pid);
    let stream = UnixStream::connect(&socket).map_err(CommandError::failed)?;
    let reader = stream.try_clone().map_err(CommandError::failed)?;
    let writer = stream.try_clone().map_err(CommandError::failed)?;
    let end = Box::new(move || {
        let _ = stream.shutdown(Shutdown::Both);
    });
    // A display server that stops reading closes the view rather than
    // piling up the page's input.
    let key = shared
        .views
        .add(owner, Box::new(writer), None, end, WhenFull::Close)?;
    let lease = shared.viewer_leases.acquire_app(app, pid);
    let app = app.clone();
    std::thread::spawn(move || {
        let _lease = lease;
        bridge::pump(reader, READ_CHUNK, |data| {
            bridge::send_bytes(&events, data.to_vec())
        });
        bridge::send_event(&events, ViewEvent::Closed);
        Manager::state::<Shared>(&app).views.forget(key);
    });
    Ok(key)
}

pub(super) fn agent_status(shared: &Shared, id: &str) -> CommandResult<AgentBrowserStatus> {
    let profile = shared.core.profile(id)?;
    let enabled = profile
        .browser
        .as_ref()
        .is_some_and(anclav_domain::BrowserPersona::agent_control);
    Ok(read_state(&shared.core.runtime.view_socket(&profile.id)).into_status(enabled))
}

pub(super) fn agent_stop(
    app: &AppHandle,
    shared: &Shared,
    id: &str,
    disable: Option<bool>,
) -> CommandResult<AgentBrowserStatus> {
    let profile = shared.core.profile(id)?;
    let state = pause_agent(&shared.core.runtime.view_socket(&profile.id)).map_err(CommandError::failed)?;
    let enabled = if disable.unwrap_or(false) {
        let _ = shared.core.browser_for(&profile).change(
            &profile.id,
            BrowserChange::AgentControl(false),
            &mut rand::rng(),
        )?;
        crate::profiles::changed(app, shared, &profile.id);
        false
    } else {
        profile
            .browser
            .as_ref()
            .is_some_and(anclav_domain::BrowserPersona::agent_control)
    };
    Ok(state.into_status(enabled))
}

pub(super) fn agent_resume(shared: &Shared, id: &str) -> CommandResult<AgentBrowserStatus> {
    let profile = shared.core.profile(id)?;
    let state = resume_agent(&shared.core.runtime.view_socket(&profile.id)).map_err(CommandError::failed)?;
    let enabled = profile
        .browser
        .as_ref()
        .is_some_and(anclav_domain::BrowserPersona::agent_control);
    Ok(state.into_status(enabled))
}
