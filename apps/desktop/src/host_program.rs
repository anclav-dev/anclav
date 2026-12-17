//! Programs anclav starts on this computer for the person (a terminal, the
//! file manager, the web browser, an editor): made by
//! [`anclav_host_program::for_the_person`] (the person's environment, less what
//! an `AppImage` run set for itself) and started here.

use std::process::{Command, Stdio};

pub use anclav_host_program::for_the_person as command;

use crate::error::{CommandError, CommandResult};

/// Starts `cmd` for the person; `failed` is the error when it does not start.
/// macOS `open` returns at once and says whether it worked, so it is waited
/// for. On Linux the program may stay in the foreground until its window
/// closes (a terminal, or `xdg-open` handing a folder to a file manager
/// under a plain window manager): it is not waited for, only reaped.
pub fn launch(mut cmd: Command, failed: impl Fn() -> CommandError) -> CommandResult<()> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if cfg!(target_os = "macos") {
        return match cmd.status() {
            Ok(status) if status.success() => Ok(()),
            _ => Err(failed()),
        };
    }
    let mut child = cmd.spawn().map_err(|_| failed())?;
    let _ = std::thread::Builder::new()
        .name("host-program-reap".into())
        .spawn(move || {
            let _ = child.wait();
        });
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_updater_clears_the_same_names() {
        for name in anclav_host_program::APPIMAGE_VARS {
            assert!(
                crate::app_update_install::LINUX_RELAUNCH_SCRIPT.contains(&format!(" {name}")),
                "{name}"
            );
        }
    }
}
