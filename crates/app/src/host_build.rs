//! Use case and pure ports for the sandboxed macOS host build bridge ([ADR 0030]).
//!
//! `anclav-app` owns only the domain-level ports ([`HostBuildRunner`] and
//! [`HostBuildTrustStore`]) and orchestration ([`HostBuildService`]); concrete
//! Seatbelt/APFS execution lives in `anclav-host-build` and is wired at the
//! composition roots (`cli`, `apps/desktop`).

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use anclav_domain::{ProfileId, ProjectError, ProjectName};

use crate::error::{AppError, StepExt};
use crate::ports::{PortResult, ProfileStore};
use crate::stored::load;

/// Exact length of a lowercase hex SHA-256 `Script-Gated` trust digest.
pub const TRUST_DIGEST_HEX_LEN: usize = 64;

/// Returns `true` when `digest` is a valid 64-character lowercase hex SHA-256 string.
pub fn is_valid_trust_digest(digest: &str) -> bool {
    digest.len() == TRUST_DIGEST_HEX_LEN && digest.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Allowlisted host build tools exposed across the host build bridge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HostBuildTool {
    Cargo,
    Swift,
    Xcodebuild,
    Xcrun,
    Codesign,
    Open,
    Npm,
    Pnpm,
}

impl HostBuildTool {
    /// Returns the canonical executable name for this allowlisted tool.
    pub fn as_str(self) -> &'static str {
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

impl fmt::Display for HostBuildTool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl TryFrom<&str> for HostBuildTool {
    type Error = AppError;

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
            other => Err(AppError::UnsupportedBuildTool(other.to_owned())),
        }
    }
}

/// Persisted `Script-Gated` approval baseline for one `(profile, project)` pair.
///
/// Maps each approved relative build-script path to its SHA-256 entry hash so
/// future `NeedsApproval` diffs report only the scripts that actually changed.
/// Never holds host secrets, file contents, or host filesystem paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostBuildApproval {
    pub digest: String,
    pub approved_at: u64,
    pub scripts: BTreeMap<String, String>,
}

/// Structured build request handed from [`HostBuildService`] to [`HostBuildRunner`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostBuildRequest {
    pub profile_id: ProfileId,
    pub project_name: ProjectName,
    pub host_project_dir: PathBuf,
    pub tool: HostBuildTool,
    pub args: Vec<String>,
    pub approved: Option<HostBuildApproval>,
}

/// Outcome of a `Script-Gated` host build invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostBuildOutcome {
    /// Build scripts matched the approved baseline (or none exist) and the tool ran.
    Completed {
        exit_code: i32,
        timed_out: bool,
        redacted_stdout: String,
        redacted_stderr: String,
        duration_ms: u64,
        stdout_truncated: bool,
        stderr_truncated: bool,
    },
    /// One or more build-affecting files changed and require explicit user approval.
    NeedsApproval {
        changed_scripts: Vec<String>,
        digest: String,
    },
}

/// Exclusive lock over the persistent host-build trust store, held until dropped.
#[must_use = "the lock is released when this is dropped"]
pub struct HostBuildTrustLock {
    _guard: Box<dyn std::any::Any>,
}

impl HostBuildTrustLock {
    /// Holds `guard` (whatever keeps the adapter's lock) until dropped.
    pub fn new(guard: impl std::any::Any) -> Self {
        Self {
            _guard: Box::new(guard),
        }
    }
}

impl fmt::Debug for HostBuildTrustLock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("HostBuildTrustLock")
    }
}

/// Port for executing sandboxed host builds (Phase 1 `LocalSandboxedMac`, Phase 2 `RemoteMac`).
pub trait HostBuildRunner {
    fn run(&self, request: &HostBuildRequest) -> PortResult<HostBuildOutcome>;
}

/// Port for persisting `Script-Gated` build-script approvals per `(ProfileId, project_name)`.
pub trait HostBuildTrustStore {
    fn get(&self, profile: &ProfileId, project: &str) -> PortResult<Option<HostBuildApproval>>;
    fn set(&self, profile: &ProfileId, project: &str, approval: &HostBuildApproval) -> PortResult<()>;
    fn revoke(&self, profile: &ProfileId, project: &str) -> PortResult<bool>;
    fn revoke_profile(&self, profile: &ProfileId) -> PortResult<()>;
    fn lock(&self) -> PortResult<HostBuildTrustLock>;
}

/// Orchestrates `Script-Gated` host builds and persistent build-script approvals.
#[derive(Debug)]
pub struct HostBuildService<'a, P, T, R> {
    profiles: &'a P,
    trust: &'a T,
    runner: &'a R,
}

impl<'a, P: ProfileStore, T: HostBuildTrustStore, R: HostBuildRunner> HostBuildService<'a, P, T, R> {
    pub fn new(profiles: &'a P, trust: &'a T, runner: &'a R) -> Self {
        Self {
            profiles,
            trust,
            runner,
        }
    }

    /// Runs an offline sandboxed host build for a local profile's synced project.
    pub fn run(
        &self,
        profile_id: &ProfileId,
        project_name: &str,
        tool: HostBuildTool,
        args: Vec<String>,
    ) -> Result<HostBuildOutcome, AppError> {
        let (project_name, host_project_dir) = self.resolve_local_project(profile_id, project_name)?;
        // Fail closed if a stored digest on disk is malformed.
        let approved = self
            .trust
            .get(profile_id, project_name.as_str())
            .step("read host build trust approval")?
            .filter(|a| is_valid_trust_digest(&a.digest));

        let request = HostBuildRequest {
            profile_id: profile_id.clone(),
            project_name,
            host_project_dir,
            tool,
            args,
            approved,
        };
        self.runner.run(&request).step("run host build")
    }

    /// Reads the stored approval for `(profile_id, project_name)`, if any.
    pub fn approval(
        &self,
        profile_id: &ProfileId,
        project_name: &str,
    ) -> Result<Option<HostBuildApproval>, AppError> {
        Ok(self
            .trust
            .get(profile_id, project_name)
            .step("read host build trust approval")?
            .filter(|a| is_valid_trust_digest(&a.digest)))
    }

    /// Validates `digest` and persists a `Script-Gated` approval under the trust store lock.
    pub fn approve(
        &self,
        profile_id: &ProfileId,
        project_name: &str,
        digest: &str,
        scripts: BTreeMap<String, String>,
    ) -> Result<HostBuildApproval, AppError> {
        if !is_valid_trust_digest(digest) {
            return Err(AppError::InvalidTrustDigest);
        }
        let (project_name, _) = self.resolve_local_project(profile_id, project_name)?;
        let clean_scripts: BTreeMap<String, String> = scripts
            .into_iter()
            .filter(|(path, hash)| !path.trim().is_empty() && is_valid_trust_digest(hash))
            .collect();

        let approved_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let approval = HostBuildApproval {
            digest: digest.to_owned(),
            approved_at,
            scripts: clean_scripts,
        };

        let _lock = self.trust.lock().step("lock host build trust store")?;
        self.trust
            .set(profile_id, project_name.as_str(), &approval)
            .step("save host build trust approval")?;
        Ok(approval)
    }

    /// Clears the stored approval for `(profile_id, project_name)`.
    ///
    /// Idempotent and does not require the project to still exist on the profile,
    /// so it can clean up right after a project is removed.
    pub fn revoke(&self, profile_id: &ProfileId, project_name: &str) -> Result<bool, AppError> {
        let _lock = self.trust.lock().step("lock host build trust store")?;
        self.trust
            .revoke(profile_id, project_name)
            .step("revoke host build trust approval")
    }

    /// Clears all stored approvals for `profile_id` (e.g., when a profile is deleted).
    pub fn revoke_profile(&self, profile_id: &ProfileId) -> Result<(), AppError> {
        let _lock = self.trust.lock().step("lock host build trust store")?;
        self.trust
            .revoke_profile(profile_id)
            .step("revoke profile host build trust approvals")
    }

    fn resolve_local_project(
        &self,
        profile_id: &ProfileId,
        project_name: &str,
    ) -> Result<(ProjectName, PathBuf), AppError> {
        let profile = load(self.profiles, profile_id)?;
        if !profile.location.is_local() {
            return Err(AppError::OnServer(profile_id.clone()));
        }
        let project = profile
            .projects
            .iter()
            .find(|p| p.name.as_str() == project_name)
            .ok_or_else(|| ProjectError::NotFound(project_name.to_owned()))?;
        Ok((project.name.clone(), project.host_path.clone()))
    }
}

#[cfg(test)]
#[path = "host_build_tests.rs"]
mod tests;
