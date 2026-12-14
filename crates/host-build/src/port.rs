//! Unified `BuildRunner` port trait and request/outcome value types ([ADR 0030]).
//!
//! Phase 1 (`LocalSandboxedMac`) and Phase 2 (`RemoteMac`) both implement
//! [`BuildRunner`] so callers and the `vsock:7003` protocol stay backend-agnostic.

use std::path::PathBuf;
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

/// Allowlisted host build tools callable across `vsock:7003`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BuildTool {
    Cargo,
    Swift,
    Xcodebuild,
    Xcrun,
    Codesign,
    Open,
    Npm,
    Pnpm,
}

impl BuildTool {
    /// Returns the exact executable name on disk for this allowlisted tool.
    pub fn as_binary_name(self) -> &'static str {
        match self {
            Self::Cargo => "cargo",
            Self::Swift => "swift",
            Self::Xcodebuild => "xcodebuild",
            Self::Xcrun => "xcrun",
            Self::Codesign => "codesign",
            Self::Open => "open",
            Self::Npm => "npm",
            Self::Pnpm => "pnpm",
        }
    }
}

impl TryFrom<&str> for BuildTool {
    type Error = HostBuildError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        match value {
            "cargo" => Ok(Self::Cargo),
            "swift" => Ok(Self::Swift),
            "xcodebuild" => Ok(Self::Xcodebuild),
            "xcrun" => Ok(Self::Xcrun),
            "codesign" => Ok(Self::Codesign),
            "open" => Ok(Self::Open),
            "npm" => Ok(Self::Npm),
            "pnpm" => Ok(Self::Pnpm),
            other => Err(HostBuildError::UnsupportedTool {
                tool: other.to_owned(),
            }),
        }
    }
}

/// Request to execute one allowlisted macOS build over a synced project folder.
#[derive(Debug, Clone)]
pub struct BuildRequest {
    pub project_name: String,
    pub project_dir: PathBuf,
    /// Optional relative subdirectory inside `project_dir` where the command runs.
    pub cwd_rel: Option<PathBuf>,
    pub tool: BuildTool,
    pub args: Vec<String>,
    pub timeout: Duration,
    pub max_output_bytes: usize,
    /// Previously user-approved build-script baseline for `Script-Gated` enforcement.
    pub approved_baseline: Option<TrustBaseline>,
}

impl BuildRequest {
    /// Constructs a request with default timeout and output caps.
    pub fn new(
        project_name: impl Into<String>,
        project_dir: impl Into<PathBuf>,
        tool: BuildTool,
        args: Vec<String>,
    ) -> Self {
        Self {
            project_name: project_name.into(),
            project_dir: project_dir.into(),
            cwd_rel: None,
            tool,
            args,
            timeout: DEFAULT_TIMEOUT,
            max_output_bytes: DEFAULT_MAX_OUTPUT_BYTES,
            approved_baseline: None,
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
