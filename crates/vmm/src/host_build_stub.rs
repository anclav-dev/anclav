//! Stub host-build module for non-macOS builds (`anclav-vmm` on Linux KVM servers).
//! The opt-in macOS build bridge (ADR 0030) only runs on local macOS hosts.

use std::collections::BTreeMap;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anclav_vmm_protocol::{HostBuildSpec, ProjectSpec};
use anyhow::{Result, bail};

use crate::idle::Idle;
use crate::projects::Projects;

#[derive(Clone, Debug)]
pub struct ProjectAllowlist;

pub fn new_project_allowlist(_projects: BTreeMap<String, PathBuf>) -> ProjectAllowlist {
    ProjectAllowlist
}

pub fn replace_projects(_allowlist: &ProjectAllowlist, _projects: &[ProjectSpec]) {}

pub fn bind_socket(_path: &Path) -> Result<UnixListener> {
    bail!("host build bridge is only supported on macOS hosts")
}

pub fn serve(
    _listener: &UnixListener,
    _spec: HostBuildSpec,
    _allowlist: &ProjectAllowlist,
    _projects: Arc<Projects>,
    _idle: &Arc<Idle>,
) {
}
