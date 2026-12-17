//! I/O, framing, trust-baseline reading, and allowlist helpers for `host_build` (ADR 0030).

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anclav_domain::HostBuildMode;
use anclav_guest_protocol::host_build::{HostBuildWireResponse, MAX_RESPONSE_BYTES};
use anclav_host_build::{HostBuildError, TrustBaseline, TrustDigest};
use anclav_vmm_protocol::host_build::{HostBuildLast, HostBuildResult, write_last_build};
use anclav_vmm_protocol::{HostBuildSpec, ProjectSpec};
use serde::Deserialize;

/// Private owner-only mode for `host-build.sock` and the trust lock file.
pub(crate) const PRIVATE_FILE_MODE: u32 = 0o600;
/// Lock file beside `host-build-trust.json` shared with `FsHostBuildTrustStore`.
const TRUST_LOCK_FILE: &str = "host-build-trust.lock";
/// Minimum remaining duration passed to `SO_RCVTIMEO` so microsecond truncation never yields `0` (infinite).
const MIN_SOCKET_TIMEOUT: Duration = Duration::from_millis(1);
/// Fallback truncation marker when JSON escaping pushes a response over `MAX_RESPONSE_BYTES`.
const FRAME_TRUNCATED_NOTE: &str = "\n[output truncated to fit frame]\n";
/// Safety headroom reserved for JSON framing and metadata fields.
const FRAME_METADATA_RESERVE: usize = 4 * 1024;

/// Live project allowlist shared between `host_build::serve` and `control::Machine`.
pub type ProjectAllowlist = Arc<RwLock<BTreeMap<String, PathBuf>>>;

/// Creates a new shared project allowlist from the initial spec map.
fn new_project_allowlist(initial: BTreeMap<String, PathBuf>) -> ProjectAllowlist {
    Arc::new(RwLock::new(initial))
}

/// What a running machine's bridge shares with its control socket: the projects
/// it may build, and whether the person changed the bridge's mode since the
/// machine started. A changed mode stops the bridge at once (every run killed,
/// every question answered no) until the machine starts again with the new one;
/// changing it back resumes it.
#[derive(Clone, Debug)]
pub struct Live {
    pub projects: ProjectAllowlist,
    stopped: Arc<AtomicBool>,
    booted: HostBuildMode,
}

impl Live {
    /// The bridge of a machine started with `spec`.
    pub fn new(spec: &HostBuildSpec) -> Self {
        Self {
            projects: new_project_allowlist(spec.projects.clone()),
            stopped: Arc::new(AtomicBool::new(false)),
            booted: spec.effective_mode(),
        }
    }

    pub(crate) fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }

    /// The flag a run watches to end at once.
    pub(crate) fn stop_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.stopped)
    }
}

/// The refusal once the person changed the bridge's mode while the machine runs.
pub(crate) const STOPPED: &str = "host builds were changed in the settings: restart the machine";
/// How long a run waits for the one before it (the machine waits 31 minutes in all).
const TURN_WAIT: Duration = Duration::from_secs(30 * 60);
/// How often a waiting run looks whether the bridge was stopped.
const TURN_LOOK: Duration = Duration::from_secs(1);

/// One run at a time per machine, in the order they come; a waiting run gives up
/// when the bridge is stopped or after [`TURN_WAIT`].
#[derive(Default)]
pub(crate) struct Turn {
    busy: Mutex<bool>,
    freed: Condvar,
}

pub(crate) struct TurnGuard<'a>(&'a Turn);

impl Turn {
    pub(crate) fn take(&self, live: &Live) -> Option<TurnGuard<'_>> {
        let deadline = Instant::now() + TURN_WAIT;
        let mut busy = self.busy.lock().unwrap_or_else(PoisonError::into_inner);
        while *busy {
            let now = Instant::now();
            if live.is_stopped() || now >= deadline {
                return None;
            }
            busy = self
                .freed
                .wait_timeout(busy, TURN_LOOK.min(deadline - now))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        *busy = true;
        Some(TurnGuard(self))
    }
}

impl Drop for TurnGuard<'_> {
    fn drop(&mut self) {
        *self.0.busy.lock().unwrap_or_else(PoisonError::into_inner) = false;
        self.0.freed.notify_one();
    }
}

/// The person set the bridge's mode to `mode` (see [`Live`]).
pub fn set_mode(live: &Live, mode: HostBuildMode) {
    let stop = mode != live.booted;
    if live.stopped.swap(stop, Ordering::AcqRel) != stop {
        crate::diag::diag!(
            "host-build: {}",
            if stop {
                "stopped, its mode changed"
            } else {
                "resumed"
            }
        );
    }
}

/// Replaces the live project allowlist from an updated `ControlRequest::Projects` list.
///
/// Detached projects are removed immediately; newly attached projects take effect
/// without restarting the VM.
pub fn replace_projects(allowlist: &ProjectAllowlist, projects: &[ProjectSpec]) {
    let next: BTreeMap<String, PathBuf> = projects
        .iter()
        .map(|p| (p.name.clone(), p.host_path.clone()))
        .collect();
    *allowlist.write().unwrap_or_else(PoisonError::into_inner) = next;
}

/// Looks up `project` in the live allowlist, returning its synced host directory if present.
pub(crate) fn lookup_project(allowlist: &ProjectAllowlist, project: &str) -> Option<PathBuf> {
    allowlist
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .get(project)
        .cloned()
}

/// Total-deadline `Read` adapter over a [`UnixStream`].
///
/// Prevents trickle-slowloris attacks where a guest sends 1 byte per `SO_RCVTIMEO`
/// interval: before every `read()`, the socket's receive timeout is tightened to
/// the remaining time until `deadline`.
pub(crate) struct DeadlineReader<'a> {
    stream: &'a mut UnixStream,
    deadline: Instant,
}

impl<'a> DeadlineReader<'a> {
    pub(crate) fn new(stream: &'a mut UnixStream, timeout: Duration) -> Self {
        Self {
            stream,
            deadline: Instant::now() + timeout,
        }
    }
}

impl Read for DeadlineReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let Some(remaining) = self.deadline.checked_duration_since(Instant::now()) else {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "request read deadline exceeded",
            ));
        };
        if remaining < MIN_SOCKET_TIMEOUT {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "request read deadline exceeded",
            ));
        }
        self.stream.set_read_timeout(Some(remaining))?;
        self.stream.read(buf)
    }
}

#[derive(Debug, Deserialize)]
struct StoredApproval {
    digest: String,
    #[serde(default)]
    scripts: BTreeMap<String, String>,
}

type TrustTable = BTreeMap<String, BTreeMap<String, StoredApproval>>;

/// Read-only lookup of the user-approved `Script-Gated` baseline for `(profile_id, project)`.
///
/// Acquires a shared flock on `host-build-trust.lock` beside `trust_store_path`
/// so reads synchronize with `FsHostBuildTrustStore` writers without ever mutating
/// the trust file from inside `anclav-vmm`.
pub(crate) fn load_approved_baseline(
    trust_store_path: &Path,
    profile_id: &str,
    project: &str,
) -> io::Result<Option<TrustBaseline>> {
    if !trust_store_path.exists() {
        return Ok(None);
    }

    let _lock = acquire_shared_trust_lock(trust_store_path)?;
    let bytes = match fs::read(trust_store_path) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let table: TrustTable =
        serde_json::from_slice(&bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;

    let Some(entry) = table.get(profile_id).and_then(|p| p.get(project)) else {
        return Ok(None);
    };
    let Some(digest) = TrustDigest::parse(&entry.digest) else {
        // Fail closed on a malformed stored digest so the build requires fresh approval.
        return Ok(None);
    };
    let scripts = entry
        .scripts
        .iter()
        .filter(|(path, hash)| !path.trim().is_empty() && TrustDigest::parse(hash.as_str()).is_some())
        .map(|(path, hash)| (path.clone(), hash.clone()))
        .collect();

    Ok(Some(TrustBaseline { digest, scripts }))
}

fn acquire_shared_trust_lock(trust_store_path: &Path) -> io::Result<Option<File>> {
    let Some(parent) = trust_store_path.parent() else {
        return Ok(None);
    };
    let lock_path = parent.join(TRUST_LOCK_FILE);
    let file = match OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(PRIVATE_FILE_MODE)
        .open(&lock_path)
    {
        Ok(f) => f,
        Err(_) => match File::open(&lock_path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        },
    };
    file.lock_shared()?;
    Ok(Some(file))
}

/// Maps any [`HostBuildError`] to a sanitized wire response, logging details on the host only.
pub(crate) fn map_error_to_response(err: &HostBuildError) -> HostBuildWireResponse {
    if let HostBuildError::PolicyDenied {
        digest,
        changed_scripts,
    } = err
    {
        return HostBuildWireResponse::NeedsApproval {
            changed_scripts: changed_scripts.clone(),
            digest: digest.clone(),
        };
    }

    let reason = match err {
        HostBuildError::UnsupportedTool { .. } => "not a developer tool on this computer".to_owned(),
        HostBuildError::InvalidArgument { reason, .. } => format!("invalid build argument: {reason}"),
        HostBuildError::SymlinkEscape { .. } => {
            "project contains a symlink pointing outside the project directory".to_owned()
        }
        HostBuildError::HardlinkRejected { .. } => {
            "project contains a hardlinked file, which is not allowed".to_owned()
        }
        HostBuildError::SpecialFileRejected { .. } => {
            "project contains a special file, which is not allowed".to_owned()
        }
        HostBuildError::InvalidPath { .. } => "invalid project path".to_owned(),
        HostBuildError::InvalidSandboxPath { .. } => "host build sandbox configuration is invalid".to_owned(),
        HostBuildError::SandboxNotAvailable { .. } => "host build sandbox is not available".to_owned(),
        HostBuildError::SnapshotFailed { .. } => "failed to prepare build snapshot".to_owned(),
        HostBuildError::Io { .. } => "host build execution failed".to_owned(),
        HostBuildError::Stopped => STOPPED.to_owned(),
        HostBuildError::RequiresFullMode { reason } => (*reason).to_owned(),
        HostBuildError::PolicyDenied { .. } => unreachable!(),
    };
    // What the machine sent (an argument, a name, a folder) stays out of the log:
    // it may be anything typed in the machine, a mistyped password included.
    crate::diag::diag!("host-build refused: {reason}");
    HostBuildWireResponse::Refused { reason }
}

/// Guarantees a serialized response fits inside [`MAX_RESPONSE_BYTES`] even under heavy JSON escaping.
pub(crate) fn fit_response_to_frame(mut resp: HostBuildWireResponse) -> HostBuildWireResponse {
    if serde_json::to_vec(&resp).is_ok_and(|b| b.len() <= MAX_RESPONSE_BYTES) {
        return resp;
    }
    let mut budget = (MAX_RESPONSE_BYTES.saturating_sub(FRAME_METADATA_RESERVE)) / 2;
    while budget > FRAME_TRUNCATED_NOTE.len() {
        if let HostBuildWireResponse::Completed {
            ref mut stdout,
            ref mut stderr,
            ..
        } = resp
        {
            truncate_at_line_boundary(stdout, budget);
            truncate_at_line_boundary(stderr, budget);
        } else {
            break;
        }
        if serde_json::to_vec(&resp).is_ok_and(|b| b.len() <= MAX_RESPONSE_BYTES) {
            return resp;
        }
        budget /= 2;
    }
    HostBuildWireResponse::Refused {
        reason: "build output exceeded maximum frame size".to_owned(),
    }
}

fn truncate_at_line_boundary(text: &mut String, max_bytes: usize) {
    if text.len() <= max_bytes {
        return;
    }
    let keep = max_bytes.saturating_sub(FRAME_TRUNCATED_NOTE.len());
    let mut end = keep.min(text.len());
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    // Drop the potentially incomplete trailing line before appending the marker.
    if let Some(nl) = text[..end].rfind('\n') {
        end = nl;
    }
    text.truncate(end);
    text.push_str(FRAME_TRUNCATED_NOTE);
}

/// Records how `project`'s build ended, for the settings.
pub(crate) fn record(run_dir: &Path, project: &str, response: &HostBuildWireResponse) {
    let result = match response {
        HostBuildWireResponse::Completed {
            exit_code: 0,
            timed_out: false,
            ..
        } => HostBuildResult::Succeeded,
        HostBuildWireResponse::Completed { .. } => HostBuildResult::Failed,
        HostBuildWireResponse::NeedsApproval { .. } => HostBuildResult::NeedsApproval,
        HostBuildWireResponse::Refused { .. } | HostBuildWireResponse::Lookup { .. } => {
            HostBuildResult::Refused
        }
    };
    write_record(run_dir, project, result);
}

pub(crate) fn write_record(run_dir: &Path, project: &str, result: HostBuildResult) {
    let finished_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let last = HostBuildLast {
        project: project.to_owned(),
        finished_at,
        result,
    };
    if let Err(e) = write_last_build(run_dir, &last) {
        crate::diag::diag!("host-build: the last build's record was not written: {e}");
    }
}

#[cfg(test)]
#[path = "host_build_io_tests.rs"]
mod tests;
