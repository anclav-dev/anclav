//! Stub host-build module for non-macOS builds (`anclav-vmm` on Linux KVM servers).
//! The opt-in macOS build bridge (ADR 0030) only runs on local macOS hosts.

use std::os::unix::net::UnixListener;
use std::path::Path;
use std::sync::Arc;

use anclav_domain::HostBuildMode;
use anclav_vmm_protocol::{HostBuildSpec, ProjectSpec};
use anyhow::{Result, bail};

use crate::idle::Idle;
use crate::projects::Projects;

#[derive(Clone, Debug)]
pub struct ProjectAllowlist;

/// The bridge's live state; nothing to hold where there is no bridge.
#[derive(Clone, Debug)]
pub struct Live {
    pub projects: ProjectAllowlist,
}

impl Live {
    pub fn new(_spec: &HostBuildSpec) -> Self {
        Self {
            projects: ProjectAllowlist,
        }
    }
}

pub fn set_mode(_live: &Live, _mode: HostBuildMode) {}

pub fn replace_projects(_allowlist: &ProjectAllowlist, _projects: &[ProjectSpec]) {}

pub fn bind_socket(_path: &Path) -> Result<UnixListener> {
    bail!("host build bridge is only supported on macOS hosts")
}

pub fn serve(
    _listener: &UnixListener,
    _spec: HostBuildSpec,
    _live: &Live,
    _projects: Arc<Projects>,
    _idle: &Arc<Idle>,
    _run_dir: &Path,
) {
}
