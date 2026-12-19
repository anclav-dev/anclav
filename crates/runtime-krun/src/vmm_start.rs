//! Starting a local `anclav-vmm` child process and waiting for its control socket.

use std::fs::{self, File};
use std::io::Write;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Instant;

use anclav_app::{BootMode, BootPlan};
use anclav_domain::ProfileId;
use anclav_vmm_client::{control, spec};
use anclav_vmm_protocol::{STATUS_FILE, VMM_LOG, VmSecrets, VmStatus, read_json, write_json_atomic};

use crate::{KrunRuntime, POLL, PRIVATE_DIR, Result, SPAWN_TIMEOUT, host_markers, records, vmm_process};

/// Different for every call in this process.
fn unique() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// Whether the VMM `pid` has started and opened its control socket.
fn is_up(dir: &Path, pid: u32) -> Result<bool> {
    let ours = read_json::<VmStatus>(&dir.join(STATUS_FILE)).is_ok_and(|s| s.pid == pid);
    Ok(ours && control::connect(dir)?.is_some())
}

impl KrunRuntime {
    pub(crate) fn start_machine(&self, id: &ProfileId, plan: &BootPlan) -> Result<()> {
        let dir = self.dir(id);
        fs::DirBuilder::new()
            .recursive(true)
            .mode(PRIVATE_DIR)
            .create(&dir)?;
        // Files a dead VMM left stay: the new one replaces them once it holds the lock.
        if self.alive(id)? {
            return Err(format!("{id} is already running").into());
        }
        records::prepare(&dir, plan.records.as_deref())?;
        Self::cleanup_mux_socket(&dir);
        Self::reap_orphan_ssh_tunnel(&dir);
        // This start's own spec and log: another start racing this one cannot
        // overwrite the running machine's (the VMM with the lock adopts them).
        let own = format!("{}-{}", std::process::id(), unique());
        let spec_name = format!("spec-{own}.json");
        let log_path = dir.join(format!("vmm-{own}.log"));
        write_json_atomic(&dir.join(&spec_name), &spec::vm_spec(plan, host_markers()))?;
        let log = File::create(&log_path)?;
        let mut cmd = Command::new(&self.vmm);
        // Nothing of the caller's environment reaches the VMM (or libkrun).
        Self::configure_vmm_env(&mut cmd);
        let mut child = cmd
            .arg(&dir)
            .arg(&spec_name)
            .stdin(Stdio::piped())
            .stdout(log.try_clone()?)
            .stderr(log)
            .process_group(0)
            .spawn()?;
        // The secrets go through a pipe, so no file ever holds them.
        if let Some(mut stdin) = child.stdin.take() {
            let secrets = VmSecrets {
                exit: plan.network.exit.split().1,
                entry: plan.network.entry.secrets(),
                sessions: plan.guest.secrets.clone(),
            };
            // A VMM that already gave up (another start won) closed its end; the
            // outcome is read below either way.
            let _ = stdin.write_all(&serde_json::to_vec(&secrets)?);
        }
        let t = Instant::now();
        let failed = |why: String| -> anclav_app::AdapterError {
            let tail = vmm_process::log_tail_of(&log_path);
            let _ = fs::remove_file(&log_path);
            let _ = fs::remove_file(dir.join(&spec_name));
            format!("{why}: {tail}").into()
        };
        while !is_up(&dir, child.id())? {
            if let Some(code) = child.try_wait()? {
                return Err(failed(format!("anclav-vmm exited ({code})")));
            }
            if t.elapsed() > vmm_process::spawn_timeout(plan, SPAWN_TIMEOUT) {
                let _ = child.kill();
                let _ = child.wait();
                Self::reap_orphan_ssh_tunnel(&dir);
                return Err(failed("anclav-vmm did not open its control socket".into()));
            }
            sleep(POLL);
        }
        // Ours is up: its log becomes the machine's.
        fs::rename(&log_path, dir.join(VMM_LOG))?;
        let on_exit = (plan.mode == BootMode::Run)
            .then(|| self.on_exit.clone())
            .flatten();
        Self::spawn_reaper(child, dir, id.clone(), on_exit);
        Ok(())
    }
}
