//! A machine's VMM as a process: its pid, what it uses of this computer, and
//! ending it by force.

use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::Read as _;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anclav_app::{MachineRuntime, RuntimeStatus};
use anclav_domain::ProfileId;
use anclav_vmm_client::control;
#[cfg(debug_assertions)]
use anclav_vmm_protocol::DEBUG_CONSOLE_ENV;
use anclav_vmm_protocol::{ControlRequest, KRUN_LOG_ENV, LOCK_FILE, PID_FILE, lock};
use rustix::process::{Pid, Signal, kill_process, test_kill_process};

use crate::{ExitHook, KrunRuntime, ProcessUsage, Result, process_usage};

/// OpenSSH `ControlMaster` mux socket created by `anclav-ssh` inside a run dir.
const SSH_MUX_SOCKET: &str = "mux";
/// PID file written by `anclav-vmm` for a running `Exit::Ssh` tunnel (`anclav_net::SSH_EXIT_PID_FILE`).
const SSH_EXIT_PID_FILE: &str = "ssh-exit.pid";
const SSH_EXIT_WORK_PREFIXES: [&str; 2] = ["s-", "ssh-exit-"];
const SSH_REAP_GRACE: Duration = Duration::from_millis(500);
const SSH_REAP_POLL: Duration = Duration::from_millis(25);
const FALLBACK_PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";
/// An `Exit::Ssh` VMM finishes its `SSH` handshake (up to 20 s) before opening
/// its control socket.
const SSH_SPAWN_TIMEOUT: Duration = Duration::from_secs(25);

/// How long `plan`'s VMM may take to open its control socket.
pub(crate) fn spawn_timeout(plan: &anclav_app::BootPlan, usual: Duration) -> Duration {
    if matches!(plan.network.exit, anclav_domain::Exit::Ssh(_)) {
        SSH_SPAWN_TIMEOUT.max(usual)
    } else {
        usual
    }
}

/// Whether `args` (a `ps -o args=` line) is our tunnel's `ssh -D <dir>/s-*/s`
/// (or legacy `ssh-exit-*/s`) or its `ssh-agent -a <dir>/s-*/a`, so PID reuse
/// never hits another profile's tunnel or the person's own `ssh -D`.
fn is_ssh_tunnel_args(args: &str, dir: &Path) -> bool {
    let Some(program) = args.split_whitespace().next() else {
        return false;
    };
    let dir_str = dir.to_string_lossy();
    let flag = match Path::new(program).file_name().and_then(|n| n.to_str()) {
        Some("ssh") => "-D",
        Some("ssh-agent") => "-a",
        _ => return false,
    };
    SSH_EXIT_WORK_PREFIXES
        .iter()
        .any(|prefix| args.contains(&format!("{flag} {dir_str}/{prefix}")))
}

fn is_ssh_tunnel_process(raw_pid: u32, dir: &Path) -> bool {
    let mut cmd = Command::new("ps");
    cmd.env_clear();
    let path = std::env::var_os("PATH").unwrap_or_else(|| OsString::from(FALLBACK_PATH));
    cmd.env("PATH", path);
    let Ok(out) = cmd
        .args(["-ww", "-p", &raw_pid.to_string(), "-o", "args="])
        .stdin(Stdio::null())
        .output()
    else {
        return false;
    };
    out.status.success() && is_ssh_tunnel_args(&String::from_utf8_lossy(&out.stdout), dir)
}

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

    /// Reaps an orphaned `ssh` exit tunnel (and the agent of a start in progress)
    /// tracked by `<dir>/ssh-exit.pid` if and only if each live PID still belongs to
    /// our `ssh -D <dir>/ssh-exit-*` or `ssh-agent -a <dir>/ssh-exit-*`, then removes
    /// the PID file and any leftover `ssh-exit-*` work directories.
    pub(crate) fn reap_orphan_ssh_tunnel(dir: &Path) {
        let pid_file = dir.join(SSH_EXIT_PID_FILE);
        let mut text = String::new();
        if let Ok(file) = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&pid_file)
        {
            let _ = file.take(32).read_to_string(&mut text);
        }
        // `ssh`'s PID, and its agent's while a start was in progress.
        for raw_pid in text.lines().take(2).filter_map(|l| l.trim().parse::<u32>().ok()) {
            Self::reap_ssh_pid(raw_pid, dir);
        }
        let _ = fs::remove_file(&pid_file);
        Self::remove_stale_work_dirs(dir);
    }

    /// Stops `raw_pid` if and only if it is still one of `dir`'s tunnel processes.
    fn reap_ssh_pid(raw_pid: u32, dir: &Path) {
        if raw_pid > 1
            && let Ok(raw_i32) = i32::try_from(raw_pid)
            && let Some(pid) = Pid::from_raw(raw_i32)
            && is_ssh_tunnel_process(raw_pid, dir)
        {
            let _ = kill_process(pid, Signal::TERM);
            let deadline = Instant::now() + SSH_REAP_GRACE;
            while Instant::now() < deadline {
                if test_kill_process(pid).is_err() || !is_ssh_tunnel_process(raw_pid, dir) {
                    break;
                }
                std::thread::sleep(SSH_REAP_POLL);
            }
            if test_kill_process(pid).is_ok() && is_ssh_tunnel_process(raw_pid, dir) {
                let _ = kill_process(pid, Signal::KILL);
            }
        }
    }

    /// Removes leftover `ssh-exit-*` work directories (never following symlinks).
    fn remove_stale_work_dirs(dir: &Path) {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if entry
                    .file_name()
                    .to_str()
                    .is_some_and(|n| SSH_EXIT_WORK_PREFIXES.iter().any(|p| n.starts_with(p)))
                    && fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_dir())
                {
                    let _ = fs::remove_dir_all(&path);
                }
            }
        }
    }

    /// Removes transient run-dir sockets and orphan exit tunnels left by a stopped or dead VMM.
    pub(crate) fn cleanup_run_sockets(dir: &Path) {
        Self::reap_orphan_ssh_tunnel(dir);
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
    pub fn usage(&self, id: &ProfileId) -> Result<Option<(u32, ProcessUsage)>> {
        if !self.alive(id)? {
            return Ok(None);
        }
        let pid = self.vmm_pid(id)?;
        Ok(process_usage(pid).map(|u| (pid, u)))
    }

    /// Ends the machine's VMM by force: only while it holds the lock, and only
    /// the process that wrote its pid file ([`crate::vmm_kill`]), so a reused pid
    /// (the file left by a VMM that died, while a new one sets up) is never hit.
    pub(crate) fn kill(&self, id: &ProfileId) -> Result<()> {
        if !self.alive(id)? {
            return Ok(());
        }
        crate::vmm_kill::kill_vmm(&self.dir(id))
    }

    /// Orderly stop with forced kill fallback: a control-socket error (e.g. dead
    /// guest agent on Linux KVM without `shutdown_fd`, or a hung VMM timeout) is
    /// treated as unable-to-ask so the stuck VMM is always killed and cleaned up.
    pub(crate) fn stop_machine(&self, id: &ProfileId, timeout: Duration) -> Result<()> {
        let dir = self.dir(id);
        let asked = match control::request(&dir, &ControlRequest::Stop) {
            Ok(resp) => resp.is_some(),
            Err(e) => {
                eprintln!("anclav: graceful stop for {id} failed ({e}); forcing kill");
                false
            }
        };
        if !asked && !self.alive(id)? {
            Self::cleanup_run_sockets(&dir);
            anclav_vmm_protocol::cleanup_links(&dir);
            return Ok(());
        }
        // A VMM that cannot be asked (still setting up, agent dead, or hung) is ended at once.
        let need_kill =
            !asked || !matches!(self.wait_stopped(id, timeout), Ok(RuntimeStatus::Stopped { .. }));
        if need_kill {
            self.kill(id)?;
            if !matches!(self.wait_stopped(id, timeout), Ok(RuntimeStatus::Stopped { .. })) {
                return Err(format!("{id} did not stop").into());
            }
        }
        Self::cleanup_run_sockets(&dir);
        anclav_vmm_protocol::cleanup_links(&dir);
        Ok(())
    }
}

/// Lines of the VMM's log shown when it died without saying why.
const LOG_TAIL_LINES: usize = 5;

/// The last lines of the VMM's log at `path`, for a start that failed.
pub(crate) fn log_tail_of(path: &Path) -> String {
    let log = fs::read_to_string(path).unwrap_or_default();
    let lines: Vec<&str> = log.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(LOG_TAIL_LINES)..].join("\n")
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests fail by panicking")]
mod tests {
    use super::*;
    use std::io::BufReader;
    use std::os::unix::net::UnixListener;

    use anclav_guest_protocol::{recv, send};
    use anclav_vmm_protocol::{CONTROL_SOCKET, ControlResponse, STATUS_FILE};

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

    #[test]
    fn stop_force_kills_and_cleans_up_when_control_socket_returns_error() {
        let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
        let run_dir = dir.path().to_path_buf();
        let (mut child, lock_file) = crate::vmm_kill::fake_vmm(&run_dir);
        let pid = child.id();
        let reaper = std::thread::spawn(move || {
            let _ = child.wait();
            drop(lock_file);
        });

        fs::write(run_dir.join(PID_FILE), pid.to_string()).unwrap();
        let status_json = serde_json::json!({
            "phase": "booting",
            "pid": pid,
            "phase_at_ms": 0,
            "applied_revision": null,
            "error": null,
        });
        fs::write(
            run_dir.join(STATUS_FILE),
            serde_json::to_vec(&status_json).unwrap(),
        )
        .unwrap();

        let mux = run_dir.join(SSH_MUX_SOCKET);
        let mux_listener = UnixListener::bind(&mux).unwrap();
        drop(mux_listener);
        assert!(mux.exists());

        let ctrl = UnixListener::bind(run_dir.join(CONTROL_SOCKET)).unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = ctrl.accept().unwrap();
            let req: ControlRequest = recv(&mut BufReader::new(stream.try_clone().unwrap())).unwrap();
            assert!(matches!(req, ControlRequest::Stop));
            send(
                &mut stream,
                &ControlResponse::Error {
                    message: "signal shutdown: guest agent is not connected".into(),
                },
            )
            .unwrap();
        });

        let runtime_dir = run_dir.clone();
        let runtime = KrunRuntime::new(PathBuf::from("/nonexistent/anclav-vmm"), move |_| {
            runtime_dir.clone()
        });
        let id = ProfileId::try_from("stuck-vm").unwrap();
        runtime.stop(&id, Duration::from_secs(5)).unwrap();

        server.join().unwrap();
        reaper.join().unwrap();
        assert!(!lock::is_held(&run_dir.join(LOCK_FILE)).unwrap());
        assert!(
            !mux.exists(),
            "stale run sockets must be cleaned up after force kill"
        );
    }

    #[test]
    fn reap_orphan_ssh_tunnel_ignores_non_ssh_pid_and_cleans_stale_files() {
        let run = Path::new("/run/a");
        let ours = "/usr/bin/ssh -F none -N -T -D /run/a/ssh-exit-1-0/s -i /run/a/ssh-exit-1-0/id.pub -- u@h";
        assert!(is_ssh_tunnel_args(ours, run));
        assert!(!is_ssh_tunnel_args(ours, Path::new("/run/b")));
        assert!(!is_ssh_tunnel_args("/usr/bin/ssh -D 127.0.0.1:1080 u@h", run));
        assert!(!is_ssh_tunnel_args("/usr/bin/ssh -D /run/a/other.sock u@h", run));
        assert!(is_ssh_tunnel_args(
            "/usr/bin/ssh-agent -D -a /run/a/ssh-exit-1-0/a",
            run
        ));
        assert!(!is_ssh_tunnel_args(
            "/usr/bin/ssh-agent -D -a /run/b/ssh-exit-1-0/a",
            run
        ));
        assert!(!is_ssh_tunnel_args("/usr/bin/ssh u@h", run));
        assert!(!is_ssh_tunnel_args("/bin/sleep 60", run));

        let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
        let mut child = Command::new("sleep").arg("60").spawn().unwrap();
        let pid_file = dir.path().join(SSH_EXIT_PID_FILE);
        fs::write(&pid_file, format!("{}\n", child.id())).unwrap();
        let work_dir = dir.path().join("ssh-exit-stale-1");
        fs::create_dir(&work_dir).unwrap();

        KrunRuntime::reap_orphan_ssh_tunnel(dir.path());
        assert!(!pid_file.exists());
        assert!(!work_dir.exists());
        assert!(
            child.try_wait().unwrap().is_none(),
            "reaper must never kill a non-ssh process on PID reuse"
        );
        let _ = child.kill();
        let _ = child.wait();
    }
}
