//! A machine's VMM as a process: its pid, what it uses of this computer, and
//! ending it by force.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::Arc;

use anclav_domain::ProfileId;
#[cfg(debug_assertions)]
use anclav_vmm_protocol::DEBUG_CONSOLE_ENV;
use anclav_vmm_protocol::{KRUN_LOG_ENV, LOCK_FILE, PID_FILE, STATUS_FILE, VmStatus, lock, read_json};

use crate::{ExitHook, KrunRuntime, Result};
#[cfg(target_os = "macos")]
use crate::{ProcessUsage, process_usage};

/// OpenSSH `ControlMaster` mux socket created by `anclav-ssh` inside a run dir.
const SSH_MUX_SOCKET: &str = "mux";

fn remove_socket_if_present(path: &Path) {
    use std::os::unix::fs::FileTypeExt;
    if let Ok(meta) = fs::symlink_metadata(path)
        && meta.file_type().is_socket()
    {
        let _ = fs::remove_file(path);
    }
}

impl KrunRuntime {
    /// Clears the child VMM's environment and forwards only explicitly allowed debug variables.
    pub(crate) fn configure_vmm_env(cmd: &mut Command) {
        cmd.env_clear();
        if let Some(level) = std::env::var_os(KRUN_LOG_ENV) {
            cmd.env(KRUN_LOG_ENV, level);
        }
        #[cfg(debug_assertions)]
        if let Some(debug_console) = std::env::var_os(DEBUG_CONSOLE_ENV) {
            cmd.env(DEBUG_CONSOLE_ENV, debug_console);
        }
    }

    /// Hook invoked when a `BootMode::Run` VMM exits and its run lock is no longer held.
    #[must_use]
    pub fn with_on_exit(mut self, hook: impl Fn(&ProfileId) + Send + Sync + 'static) -> Self {
        self.on_exit = Some(Arc::new(hook));
        self
    }

    /// Removes any stale OpenSSH `mux` socket in `dir` without touching regular files or symlinks.
    pub(crate) fn cleanup_mux_socket(dir: &Path) {
        remove_socket_if_present(&dir.join(SSH_MUX_SOCKET));
    }

    /// Removes transient run-dir sockets left by a stopped or dead VMM.
    pub(crate) fn cleanup_run_sockets(dir: &Path) {
        anclav_vmm_protocol::cleanup_entry_ssh(dir);
        anclav_vmm_protocol::cleanup_host_build(dir);
        Self::cleanup_mux_socket(dir);
        #[cfg(debug_assertions)]
        anclav_vmm_protocol::cleanup_debug_console(dir);
    }

    /// Reaps `child` on a background thread and cleans up run-dir state and any
    /// registered exit hook once the VMM's lock is released.
    pub(crate) fn spawn_reaper(mut child: Child, dir: PathBuf, id: ProfileId, on_exit: Option<ExitHook>) {
        std::thread::spawn(move || {
            let _ = child.wait();
            Self::cleanup_run_sockets(&dir);
            if let Some(hook) = on_exit
                && !lock::is_held(&dir.join(LOCK_FILE)).unwrap_or(true)
            {
                hook(&id);
            }
        });
    }

    fn vmm_pid(&self, id: &ProfileId) -> Result<u32> {
        let text = fs::read_to_string(self.dir(id).join(PID_FILE))?;
        Ok(text
            .trim()
            .parse()
            .map_err(|_| format!("{PID_FILE} holds no process id"))?)
    }

    /// What the running machine's VMM uses of this computer now, with its pid;
    /// none while the machine is stopped.
    #[cfg(target_os = "macos")]
    pub fn usage(&self, id: &ProfileId) -> Result<Option<(u32, ProcessUsage)>> {
        if !self.alive(id)? {
            return Ok(None);
        }
        let pid = self.vmm_pid(id)?;
        Ok(process_usage(pid).map(|u| (pid, u)))
    }

    /// Ends the machine's VMM by force: only while it holds the lock, and only the
    /// pid that both its pid file and its status name, so a reused pid is never hit.
    pub(crate) fn kill(&self, id: &ProfileId) -> Result<()> {
        if !self.alive(id)? {
            return Ok(());
        }
        let dir = self.dir(id);
        let pid = self.vmm_pid(id)?;
        let status = read_json::<VmStatus>(&dir.join(STATUS_FILE))?;
        if status.pid != pid {
            return Err(format!("{PID_FILE} and {STATUS_FILE} name different processes").into());
        }
        Command::new("/bin/kill")
            .args(["-KILL", &pid.to_string()])
            .status()?;
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests fail by panicking")]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    #[test]
    fn cleanup_mux_socket_removes_stale_unix_socket_and_ignores_regular_files() {
        let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
        let mux = dir.path().join(SSH_MUX_SOCKET);
        let listener = UnixListener::bind(&mux).unwrap();
        drop(listener);
        assert!(mux.exists());

        KrunRuntime::cleanup_mux_socket(dir.path());
        assert!(!mux.exists());

        // Regular file at the same path must not be removed.
        fs::write(&mux, "keep").unwrap();
        KrunRuntime::cleanup_mux_socket(dir.path());
        assert_eq!(fs::read_to_string(&mux).unwrap(), "keep");
    }
}
