//! Composition-root runner adapters bridging `anclav-app`'s [`HostBuildRunner`]
//! port to `anclav-host-build`'s [`LocalSandboxedMac`] and [`LocalFullMac`].

use anclav_app::{
    AdapterError, HostBuildApproval, HostBuildOutcome, HostBuildRequest, HostBuildRunner, HostBuildTool,
};
use anclav_host_build::env::HostEnv;
use anclav_host_build::{
    BuildRequest, BuildRunner, BuildTool, HostBuildError, LocalFullMac, LocalSandboxedMac, TrustBaseline,
    TrustDigest,
};
use anclav_store_fs::Layout;
use anyhow::{Context, Result};

/// Offline Seatbelt runner adapter for `HostBuildMode::Restricted`.
#[derive(Debug)]
pub(super) struct LocalSandboxedMacAdapter {
    pub(super) inner: LocalSandboxedMac,
}

impl LocalSandboxedMacAdapter {
    pub(super) fn from_layout(layout: &Layout) -> Result<Self> {
        let env = HostEnv::discover(layout.home()).context("discover host build environment")?;
        let cfg = env.into_local_sandbox_config(layout.home());
        Ok(Self {
            inner: LocalSandboxedMac::new(cfg),
        })
    }
}

impl HostBuildRunner for LocalSandboxedMacAdapter {
    fn run(&self, request: &HostBuildRequest) -> std::result::Result<HostBuildOutcome, AdapterError> {
        run_with_engine(&self.inner, request, true)
    }
}

/// Direct local macOS runner adapter for `HostBuildMode::Full`.
#[derive(Debug)]
pub(super) struct LocalFullMacAdapter {
    pub(super) inner: LocalFullMac,
}

impl LocalFullMacAdapter {
    pub(super) fn from_layout(layout: &Layout) -> Result<Self> {
        let env = HostEnv::discover(layout.home()).context("discover host build environment")?;
        let cfg = env.into_local_full_config();
        Ok(Self {
            inner: LocalFullMac::new(cfg),
        })
    }
}

impl HostBuildRunner for LocalFullMacAdapter {
    fn run(&self, request: &HostBuildRequest) -> std::result::Result<HostBuildOutcome, AdapterError> {
        run_with_engine(&self.inner, request, false)
    }
}

/// Stand-in runner for trust-store-only operations (`approve`, `revoke`).
#[derive(Debug)]
pub(super) struct NoopRunner;

impl HostBuildRunner for NoopRunner {
    fn run(&self, _request: &HostBuildRequest) -> std::result::Result<HostBuildOutcome, AdapterError> {
        Err("host build runner is not available for trust-only operations".into())
    }
}

fn run_with_engine(
    engine: &dyn BuildRunner,
    request: &HostBuildRequest,
    with_approval: bool,
) -> std::result::Result<HostBuildOutcome, AdapterError> {
    let mut engine_req = BuildRequest::new(
        request.project_name.as_str(),
        &request.host_project_dir,
        to_engine_tool(request.tool),
        request.args.clone(),
    );
    if with_approval && let Some(ref approved) = request.approved {
        engine_req.approved_baseline = Some(approval_to_baseline(approved)?);
    }

    match engine.run(&engine_req) {
        Ok(out) => Ok(HostBuildOutcome::Completed {
            exit_code: out.exit_code,
            timed_out: out.timed_out,
            redacted_stdout: out.redacted_stdout,
            redacted_stderr: out.redacted_stderr,
            duration_ms: out.duration_ms,
            stdout_truncated: out.stdout_truncated,
            stderr_truncated: out.stderr_truncated,
        }),
        Err(HostBuildError::PolicyDenied {
            digest,
            changed_scripts,
        }) => Ok(HostBuildOutcome::NeedsApproval {
            changed_scripts,
            digest,
        }),
        Err(err) => Err(Box::new(err)),
    }
}

pub(super) fn to_engine_tool(tool: HostBuildTool) -> BuildTool {
    match tool {
        HostBuildTool::Cargo => BuildTool::Cargo,
        HostBuildTool::Swift => BuildTool::Swift,
        HostBuildTool::Xcodebuild => BuildTool::Xcodebuild,
        HostBuildTool::Xcrun => BuildTool::Xcrun,
        HostBuildTool::Codesign => BuildTool::Codesign,
        HostBuildTool::Open => BuildTool::Open,
        HostBuildTool::Npm => BuildTool::Npm,
        HostBuildTool::Pnpm => BuildTool::Pnpm,
    }
}

pub(super) fn approval_to_baseline(
    approval: &HostBuildApproval,
) -> std::result::Result<TrustBaseline, AdapterError> {
    let digest: TrustDigest = serde_json::from_value(serde_json::Value::String(approval.digest.clone()))
        .map_err(|e| format!("decode approved trust digest: {e}"))?;
    Ok(TrustBaseline {
        digest,
        scripts: approval.scripts.clone(),
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    #[test]
    fn approval_to_baseline_decodes_digest_and_tracks_scripts() {
        let digest = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let build_hash = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
        let approval = HostBuildApproval {
            digest: digest.to_owned(),
            approved_at: 1_733_976_309,
            scripts: BTreeMap::from([
                ("Cargo.toml".into(), digest.into()),
                ("build.rs".into(), build_hash.into()),
            ]),
        };
        let baseline = approval_to_baseline(&approval).unwrap();
        assert_eq!(baseline.digest.as_str(), digest);
        assert_eq!(
            baseline.scripts.get("Cargo.toml").map(String::as_str),
            Some(digest)
        );
        assert_eq!(
            baseline.scripts.get("build.rs").map(String::as_str),
            Some(build_hash)
        );
    }
}
