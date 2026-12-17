//! Unified `BuildRunner` port trait and request/outcome value types ([ADR 0030]).
//!
//! Phase 1 (`LocalSandboxedMac`) and Phase 2 (`RemoteMac`) both implement
//! [`BuildRunner`] so callers and the `vsock:7003` protocol stay backend-agnostic.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::HostBuildError;
use crate::policy::TrustBaseline;

/// Default per-build wall-clock timeout (5 minutes).
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(300);
/// Hard upper bound on per-build wall-clock timeout (30 minutes).
pub const MAX_TIMEOUT: Duration = Duration::from_secs(1800);
/// Default per-stream output capture cap (2 MiB).
pub const DEFAULT_MAX_OUTPUT_BYTES: usize = 2 * 1024 * 1024;
/// Hard upper bound on per-stream output capture cap (16 MiB).
pub const MAX_OUTPUT_BYTES_LIMIT: usize = 16 * 1024 * 1024;

/// Request to run one of the computer's developer tools ([`crate::DeveloperTools`]) over a synced project folder.
#[derive(Debug, Clone)]
pub struct BuildRequest {
    pub project_name: String,
    pub project_dir: PathBuf,
    /// Optional relative subdirectory inside `project_dir` where the command runs.
    pub cwd_rel: Option<PathBuf>,
    /// The program's plain name; the runner finds it among the developer tools.
    pub program: String,
    pub args: Vec<String>,
    pub timeout: Duration,
    pub max_output_bytes: usize,
    /// Previously user-approved build-script baseline for `Script-Gated` enforcement.
    pub approved_baseline: Option<TrustBaseline>,
    /// Ends the run at once when set (the person turned the bridge off): the
    /// program and everything it started are killed and the run ends with
    /// [`HostBuildError::Stopped`].
    pub stop: Option<Arc<AtomicBool>>,
}

impl BuildRequest {
    /// Constructs a request with default timeout and output caps.
    pub fn new(
        project_name: impl Into<String>,
        project_dir: impl Into<PathBuf>,
        program: impl Into<String>,
        args: Vec<String>,
    ) -> Self {
        Self {
            project_name: project_name.into(),
            project_dir: project_dir.into(),
            cwd_rel: None,
            program: program.into(),
            args,
            timeout: DEFAULT_TIMEOUT,
            max_output_bytes: DEFAULT_MAX_OUTPUT_BYTES,
            approved_baseline: None,
            stop: None,
        }
    }
}

/// Redacted result returned from a host build invocation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildOutcome {
    pub exit_code: i32,
    pub timed_out: bool,
    pub redacted_stdout: String,
    pub redacted_stderr: String,
    pub duration_ms: u64,
    pub stdout_truncated: bool,
    pub stderr_truncated: bool,
}

/// Unified host build execution port (Phase 1 `LocalSandboxedMac`, Phase 2 `RemoteMac`).
pub trait BuildRunner: Send + Sync {
    /// Runs the requested build and returns redacted output and exit metadata.
    fn run(&self, request: &BuildRequest) -> Result<BuildOutcome, HostBuildError>;
}
