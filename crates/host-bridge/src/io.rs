//! I/O, framing, trust-baseline reading, permissions reading, and allowlist helpers
//! for the computer-tools bridge (ADR 0030, ADR 0038).

use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anclav_domain::PermissionsState;
use anclav_guest_protocol::host_build::{HostBuildWireResponse, MAX_RESPONSE_BYTES};
use anclav_host_build::{HostBuildError, TrustBaseline, TrustDigest, TrustSnapshot};
use anclav_vmm_protocol::host_build::{HostBuildLast, HostBuildResult, write_last_build};
use serde::Deserialize;

use crate::live::{Live, ProjectAllowlist};

/// Private owner-only mode for `host-build.sock` and lock files.
pub(crate) const PRIVATE_FILE_MODE: u32 = 0o600;
/// Lock file beside `host-build-trust.json` shared with `FsHostBuildTrustStore`.
const TRUST_LOCK_FILE: &str = "host-build-trust.lock";
/// Maximum bytes read from `host-build-trust.json` (fail-closed cap).
const TRUST_MAX_BYTES: u64 = 1024 * 1024;
/// Lock file beside `permissions.json` shared with `FsPermissions`.
const PERMISSIONS_LOCK_FILE: &str = "permissions.lock";
/// Maximum bytes read from `permissions.json` (fail-closed cap).
const PERMISSIONS_MAX_BYTES: u64 = 1024 * 1024;
/// Minimum remaining duration passed to `SO_RCVTIMEO` so microsecond truncation never yields `0` (infinite).
const MIN_SOCKET_TIMEOUT: Duration = Duration::from_millis(1);
/// Fallback truncation marker when JSON escaping pushes a response over `MAX_RESPONSE_BYTES`.
const FRAME_TRUNCATED_NOTE: &str = "\n[output truncated to fit frame]\n";
/// Safety headroom reserved for JSON framing and metadata fields.
const FRAME_METADATA_RESERVE: usize = 4 * 1024;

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
/// so reads synchronize with `FsHostBuildTrustStore` writers without mutating it.
pub(crate) fn load_approved_baseline(
    trust_store_path: &Path,
    profile_id: &str,
    project: &str,
) -> io::Result<Option<TrustBaseline>> {
    let _lock = acquire_shared_lock(trust_store_path, TRUST_LOCK_FILE)?;
    let Some(bytes) = read_regular_nofollow(trust_store_path, TRUST_MAX_BYTES, "trust store")? else {
        return Ok(None);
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

/// Outcome of reading `<ANCLAV_HOME>/permissions.json` (ADR 0038).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PermissionsLoad {
    Loaded(PermissionsState),
    Absent,
    Unreadable,
}

/// Read-only lookup of `<ANCLAV_HOME>/permissions.json` (ADR 0038), separating `Absent`
/// (`NotFound`) from `Unreadable` (symlink, oversized, corrupt JSON, or I/O error).
pub(crate) fn load_permissions(permissions_path: &Path, live: &Live) -> PermissionsLoad {
    if permissions_path.as_os_str().is_empty() {
        return PermissionsLoad::Absent;
    }
    match try_load_permissions(permissions_path) {
        Ok(Some(state)) => PermissionsLoad::Loaded(state),
        Ok(None) => PermissionsLoad::Absent,
        Err(e) => {
            live.log(&format!("host-build permissions store unreadable, failing closed: {e}"));
            PermissionsLoad::Unreadable
        }
    }
}

fn try_load_permissions(permissions_path: &Path) -> io::Result<Option<PermissionsState>> {
    let _lock = acquire_shared_lock(permissions_path, PERMISSIONS_LOCK_FILE)?;
    let Some(bytes) = read_regular_nofollow(permissions_path, PERMISSIONS_MAX_BYTES, "permissions store")?
    else {
        return Ok(None);
    };
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

fn read_regular_nofollow(path: &Path, max_bytes: u64, label: &str) -> io::Result<Option<Vec<u8>>> {
    let file = match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
    {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{label} is not a regular file"),
        ));
    }
    let mut bytes = Vec::new();
    file.take(max_bytes + 1).read_to_end(&mut bytes)?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > max_bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{label} exceeds size cap"),
        ));
    }
    Ok(Some(bytes))
}

fn acquire_shared_lock(file_path: &Path, lock_name: &str) -> io::Result<Option<File>> {
    let Some(parent) = file_path.parent() else {
        return Ok(None);
    };
    let lock_path = parent.join(lock_name);
    let file = match OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(PRIVATE_FILE_MODE)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&lock_path)
    {
        Ok(f) => f,
        Err(_) => match OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&lock_path)
        {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        },
    };
    file.lock_shared()?;
    Ok(Some(file))
}

/// Computes sorted relative build-script paths that differ between `snapshot` and `baseline`.
pub(crate) fn diff_changed_scripts(snapshot: &TrustSnapshot, baseline: &TrustBaseline) -> Vec<String> {
    let mut changed = Vec::new();
    for (path, hash) in &snapshot.scripts {
        if baseline.scripts.get(path) != Some(hash) {
            changed.push(path.clone());
        }
    }
    for path in baseline.scripts.keys() {
        if !snapshot.scripts.contains_key(path) {
            changed.push(path.clone());
        }
    }
    changed.sort();
    changed
}

/// Maps any [`HostBuildError`] to a sanitized wire response, logging details on the host only.
pub(crate) fn map_error_to_response(err: &HostBuildError, live: &Live) -> HostBuildWireResponse {
    let reason = match err {
        HostBuildError::UnsupportedTool { .. } => "this tool is not enabled for this profile".to_owned(),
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
        HostBuildError::PolicyDenied { .. } => {
            "project build scripts changed while preparing the run; try again".to_owned()
        }
    };
    // What the machine sent (an argument, a name, a folder) stays out of the log:
    // it may be anything typed in the machine, a mistyped password included.
    live.log(&format!("host-build refused: {reason}"));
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
pub(crate) fn record(run_dir: &Path, project: &str, response: &HostBuildWireResponse, live: &Live) {
    let result = match response {
        HostBuildWireResponse::Completed {
            exit_code: 0,
            timed_out: false,
            ..
        } => HostBuildResult::Succeeded,
        HostBuildWireResponse::Completed { .. } => HostBuildResult::Failed,
        HostBuildWireResponse::Denied { .. }
        | HostBuildWireResponse::Refused { .. }
        | HostBuildWireResponse::EnableResult { .. } => HostBuildResult::Refused,
    };
    write_record(run_dir, project, result, live);
}

pub(crate) fn write_record(run_dir: &Path, project: &str, result: HostBuildResult, live: &Live) {
    let finished_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let last = HostBuildLast {
        project: project.to_owned(),
        finished_at,
        result,
    };
    if let Err(e) = write_last_build(run_dir, &last) {
        live.log(&format!(
            "host-build: the last build's record was not written: {e}"
        ));
    }
}

#[cfg(test)]
#[path = "io_tests.rs"]
mod tests;
