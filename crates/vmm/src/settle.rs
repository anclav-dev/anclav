//! What a machine started on this computer ends with it, however the VMM ends.
//!
//! libkrun ends the VMM with `_exit` when the guest powers off (a `poweroff` or
//! `reboot` in the guest, a kernel panic): no destructor and no `atexit`
//! handler runs, and the process that started the machine may be long gone (a
//! command line closed, the app quit). So each VMM, once it holds its run
//! directory, starts a settler (`anclav-vmm --settle <run-dir>`): a small
//! process that waits on a pipe only the VMM holds. The kernel closes the pipe
//! when the VMM ends, by any way, a kill or a crash included; the settler then
//! ends the machine's SSH exit and entry tunnels (a free local SOCKS port into
//! the person's server otherwise) and removes their keys, pid files and
//! sockets from the run directory.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::time::{Duration, Instant};

use anclav_vmm_protocol::{ENTRY_SSH_PID, LOCK_FILE, PID_FILE, lock};
use anyhow::{Context, Result};
use rustix::process::{Pid, test_kill_process};

/// The first argument that makes `anclav-vmm` a settler.
pub const FLAG: &str = "--settle";
/// How long the settler keeps trying for the run directory while it is busy
/// but no other VMM is seen in it: the ended VMM's lock going a moment after
/// its pipe, a status checker's instant, a start that has not written its pid.
const PATIENCE: Duration = Duration::from_secs(30);
const RETRY: Duration = Duration::from_millis(20);

/// Starts the settler of the VMM holding `run_dir`; the VMM keeps what this
/// returns for its whole life (dropping it is the VMM's end to the settler).
pub fn spawn(run_dir: &Path) -> Result<ChildStdin> {
    let exe = std::env::current_exe().context("find anclav-vmm for its settler")?;
    // This run's entry tunnel, started before its VMM: a later start's is not ours.
    let entry = fs::read_to_string(run_dir.join(ENTRY_SSH_PID)).unwrap_or_default();
    let mut settler = Command::new(exe)
        .arg(FLAG)
        .arg(run_dir)
        .arg(entry.trim())
        .arg(std::process::id().to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("start the settler")?;
    settler.stdin.take().context("the settler's pipe")
}

/// The settler: `args` are the run directory, its entry tunnel's pid (empty
/// for none) and the VMM's own pid, as the VMM gave them. Waits for the VMM's
/// end, then leaves the run directory as a stopped machine's.
pub fn run(mut args: impl Iterator<Item = OsString>) -> Result<()> {
    let usage = "usage: anclav-vmm --settle <run-dir> <entry tunnel pid> <vmm pid>";
    let run_dir = PathBuf::from(args.next().context(usage)?);
    let entry = args.next().context(usage)?;
    let vmm = args.next().context(usage)?;
    let _ = io::copy(&mut io::stdin().lock(), &mut io::sink());
    leftovers_once_gone(&run_dir, &entry.to_string_lossy(), &vmm.to_string_lossy())
}

/// Cleans up after the VMM of `run_dir` (pid `vmm`), which ended: unless a
/// new VMM holds the directory already (it cleaned up as it started). The
/// directory's lock is held meanwhile, so no new VMM starts while it is
/// cleaned. A busy lock alone is no new VMM (a checker, the ended one's lock
/// not let go yet): only the pid file naming another live process is.
/// `entry`: this run's entry tunnel pid (empty for none), as it was when the
/// VMM started.
pub(crate) fn leftovers_once_gone(run_dir: &Path, entry: &str, vmm: &str) -> Result<()> {
    let lock_file = run_dir.join(LOCK_FILE);
    let since = Instant::now();
    let _held = loop {
        if let Some(held) = lock::lock_for_life(&lock_file).context("lock the run directory")? {
            break held;
        }
        if another_vmm(run_dir, vmm) || since.elapsed() >= PATIENCE {
            return Ok(());
        }
        std::thread::sleep(RETRY);
    };
    let now = fs::read_to_string(run_dir.join(ENTRY_SSH_PID)).unwrap_or_default();
    if now.trim() == entry.trim() {
        anclav_vmm_protocol::cleanup_entry_ssh(run_dir);
    }
    leftovers(run_dir);
    Ok(())
}

/// Whether the run directory's pid file names a live process other than the
/// ended VMM `vmm`: a VMM started since, which holds the directory.
fn another_vmm(run_dir: &Path, vmm: &str) -> bool {
    let now = fs::read_to_string(run_dir.join(PID_FILE)).unwrap_or_default();
    let now = now.trim();
    now != vmm.trim()
        && now
            .parse::<i32>()
            .ok()
            .and_then(Pid::from_raw)
            .is_some_and(|pid| test_kill_process(pid).is_ok())
}

/// What the machine's VMM started on this computer, ended and removed: its
/// exit tunnel (with its key), the host build bridge's socket.
pub(crate) fn leftovers(run_dir: &Path) {
    anclav_net::reap_orphan_ssh_tunnel(&run_dir.join(anclav_net::SSH_EXIT_PID_FILE));
    anclav_vmm_protocol::cleanup_host_build(run_dir);
    #[cfg(debug_assertions)]
    anclav_vmm_protocol::cleanup_debug_console(run_dir);
}
