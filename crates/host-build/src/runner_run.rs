//! What every caged run does, whichever cage holds it ([ADR 0030], [ADR 0037]):
//! the request's limits checked, the project copied and checked on the copy,
//! enabled programs validated, and the output redacted of the computer's
//! identity and the run's own folders.
//!
//! [ADR 0030]: ../../docs/adr/0030-host-build-bridge.md
//! [ADR 0037]: ../../docs/adr/0037-computer-tools.md

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use crate::args::{validate_args, validate_args_before_cwd};
use crate::cargo_home::RUSTUP_PROXIES;
use crate::error::HostBuildError;
use crate::full_runner::resolve_cwd_inside_root;
use crate::policy::{TrustDecision, evaluate_directory};
use crate::port::{BuildOutcome, BuildRequest, MAX_TIMEOUT};
use crate::redact::{LogRedactor, RedactConfig};
use crate::runner::canonicalize_if_exists;
use crate::runner_proc::CapturedRun;
use crate::snapshot::{ProjectSnapshot, create_snapshot, validate_project_name};
use crate::tools::Program;

/// Any execute bit.
const EXEC_BITS: u32 = 0o111;

/// The project copy a run works in, checked.
pub(crate) struct Checked {
    pub(crate) canonical_project: PathBuf,
    pub(crate) snapshot: ProjectSnapshot,
    /// Where the program starts, inside the copy (links resolved).
    pub(crate) effective_cwd: PathBuf,
}

/// Who the computer is, as its output must never say.
pub(crate) struct Identity<'a> {
    pub(crate) home: PathBuf,
    pub(crate) username: &'a str,
    pub(crate) hostname: &'a str,
}

/// Refuses a request whose project name, arguments or timeout break the rules.
pub(crate) fn validate_request(req: &BuildRequest) -> Result<(), HostBuildError> {
    validate_project_name(&req.project_name)?;
    validate_args_before_cwd(&req.args)?;
    if req.timeout.is_zero() || req.timeout > MAX_TIMEOUT {
        return Err(HostBuildError::InvalidArgument {
            arg: format!("{}s", req.timeout.as_secs()),
            reason: "timeout must be between 1s and 1800s",
        });
    }
    Ok(())
}

/// The enabled program at `path` (absolute, an executable regular file); one of
/// rustup's proxies in `cargo_home`'s `bin` runs with the build's own homes.
pub(crate) fn enabled_program(
    path: &Path,
    name: &str,
    cargo_home: Option<&Path>,
) -> Result<Program, HostBuildError> {
    let unsupported = || HostBuildError::UnsupportedTool {
        tool: name.to_owned(),
    };
    if !path.is_absolute() {
        return Err(unsupported());
    }
    let meta = fs::metadata(path).map_err(|_| unsupported())?;
    if !meta.is_file() || meta.permissions().mode() & EXEC_BITS == 0 {
        return Err(unsupported());
    }
    let proxy = path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| RUSTUP_PROXIES.contains(&n));
    let in_cargo_bin = cargo_home
        .zip(path.parent())
        .is_some_and(|(home, dir)| canonicalize_if_exists(dir) == canonicalize_if_exists(&home.join("bin")));
    Ok(Program {
        name: name.to_owned(),
        path: path.to_path_buf(),
        rust_toolchain: proxy && in_cargo_bin,
    })
}

/// Copies the request's project into `work` and checks the copy: the arguments
/// against where the program really runs, the build scripts against the approved
/// baseline. The copy comes FIRST, so the live tree changing after the check
/// cannot slip anything in.
pub(crate) fn checked_snapshot(request: &BuildRequest, work: &Path) -> Result<Checked, HostBuildError> {
    let canonical_project = fs::canonicalize(&request.project_dir)
        .map_err(|e| HostBuildError::io("canonicalize request project_dir", e))?;
    let snapshot = create_snapshot(&canonical_project, work, &request.project_name)?;
    let effective_cwd = resolve_cwd_inside_root(snapshot.snapshot_dir(), request.cwd_rel.as_deref())?;
    validate_args(
        &request.args,
        effective_cwd.strip_prefix(snapshot.snapshot_dir()).ok(),
    )?;
    let (_, decision) = evaluate_directory(snapshot.snapshot_dir(), request.approved_baseline.as_ref())?;
    if let TrustDecision::NeedsApproval {
        changed_scripts,
        digest,
    } = decision
    {
        return Err(HostBuildError::PolicyDenied {
            digest: digest.into_string(),
            changed_scripts,
        });
    }
    Ok(Checked {
        canonical_project,
        snapshot,
        effective_cwd,
    })
}

/// The outcome of `run`, its output redacted of `who` and of the run's folders
/// (`root`: the bridge's own place).
pub(crate) fn redacted_outcome(
    run: &CapturedRun,
    request: &BuildRequest,
    checked: &Checked,
    root: PathBuf,
    who: Identity<'_>,
) -> BuildOutcome {
    let snapshot = &checked.snapshot;
    let redactor = LogRedactor::new(&RedactConfig {
        project_name: request.project_name.clone(),
        host_project_dir: checked.canonical_project.clone(),
        snapshot_dir: Some(snapshot.snapshot_dir().to_path_buf()),
        scratch_home: Some(snapshot.scratch_home().to_path_buf()),
        scratch_tmp: Some(snapshot.scratch_tmp().to_path_buf()),
        work_root: Some(snapshot.work_root().to_path_buf()),
        scratch_root: Some(root),
        host_home: who.home,
        host_username: who.username.to_owned(),
        host_hostname: who.hostname.to_owned(),
    });
    BuildOutcome {
        exit_code: run.exit_code,
        timed_out: run.timed_out(),
        redacted_stdout: redactor.redact_captured_output(&run.stdout, run.stdout_truncated),
        redacted_stderr: redactor.redact_captured_output(&run.stderr, run.stderr_truncated),
        duration_ms: run.duration_ms,
        stdout_truncated: run.stdout_truncated,
        stderr_truncated: run.stderr_truncated,
        landlock: None,
    }
}
