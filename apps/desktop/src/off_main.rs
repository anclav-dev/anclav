//! A command's work off the window's thread. Tauri runs a synchronous command
//! on the main thread, so reading files, asking a VMM over its socket or running
//! a program there holds up the window; such commands are `async` and do their
//! work on a thread meant for blocking.

use tauri::Manager;
use crate::AppHandle;

use crate::Shared;
use crate::error::{CommandError, CommandResult};

/// Runs `work` with the app and what every command shares on a blocking thread.
pub async fn run<T: Send + 'static>(
    app: AppHandle,
    work: impl FnOnce(&AppHandle, &Shared) -> CommandResult<T> + Send + 'static,
) -> CommandResult<T> {
    tauri::async_runtime::spawn_blocking(move || work(&app, &app.state::<Shared>()))
        .await
        .map_err(CommandError::failed)?
}
