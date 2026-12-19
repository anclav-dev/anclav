//! Programs anclav starts on this computer for the person (a terminal, the
//! file manager, the web browser, an editor): made by
//! [`anclav_host_program::for_the_person`] (the person's environment, less what
//! an `AppImage` run set for itself) and started here.

use std::process::Command;
#[cfg(not(target_os = "macos"))]
use std::process::Stdio;
#[cfg(target_os = "macos")]
use std::time::Duration;

pub use anclav_host_program::for_the_person as command;

use crate::error::{CommandError, CommandResult};

/// Upper bound for macOS `/usr/bin/open` so a Gatekeeper or `LaunchServices`
/// stall never hangs the caller indefinitely.
#[cfg(target_os = "macos")]
const MACOS_LAUNCH_TIMEOUT: Duration = Duration::from_secs(15);

/// Runs `cmd` synchronously on macOS with a wall-clock `timeout`, failing
/// cleanly on timeout, spawn error, or non-zero exit status.
#[cfg(target_os = "macos")]
pub fn launch_bounded(
    mut cmd: Command,
    timeout: Duration,
    failed: impl Fn() -> CommandError,
) -> CommandResult<()> {
    let limits = anclav_host_program::RunLimits::new(timeout, 0, 0);
    match anclav_host_program::run_bounded(&mut cmd, limits) {
        Ok(out) if out.status.success() => Ok(()),
        _ => Err(failed()),
    }
}

/// Starts `cmd` for the person; `failed` is the error when it does not start.
/// macOS `open` returns quickly when healthy, so it is waited for with a
/// bounded deadline (preventing indefinite hangs on Gatekeeper dialogs). On
/// Linux the program may stay in the foreground until its window closes (a
/// terminal, or `xdg-open` handing a folder to a file manager under a plain
/// window manager): it is not waited for, only reaped.
pub fn launch(cmd: Command, failed: impl Fn() -> CommandError) -> CommandResult<()> {
    #[cfg(target_os = "macos")]
    {
        launch_bounded(cmd, MACOS_LAUNCH_TIMEOUT, failed)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let mut cmd = cmd;
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut child = cmd.spawn().map_err(|_| failed())?;
        let _ = std::thread::Builder::new()
            .name("host-program-reap".into())
            .spawn(move || {
                let _ = child.wait();
            });
        Ok(())
    }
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

    #[cfg(target_os = "macos")]
    #[test]
    fn bounded_launch_fails_on_nonzero_exit_and_timeout() {
        use std::process::Command;
        use std::time::Duration;

        use crate::error::CommandError;

        let failed = || CommandError::failed("launch failed");
        assert!(super::launch_bounded(Command::new("/usr/bin/true"), Duration::from_secs(2), failed).is_ok());
        assert!(
            super::launch_bounded(Command::new("/usr/bin/false"), Duration::from_secs(2), failed).is_err()
        );
        let mut slow = Command::new("/bin/sleep");
        slow.arg("5");
        assert!(super::launch_bounded(slow, Duration::from_millis(100), failed).is_err());
    }
}
