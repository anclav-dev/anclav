//! Computer tools & host build plan types passed from use cases to the VMM runtime (ADR 0038).

use std::collections::BTreeMap;
use std::path::PathBuf;

use anclav_domain::HostBuildMode;

/// One runnable computer tool enabled for a profile (ADR 0038).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnabledToolPlan {
    pub id: String,
    pub name: String,
    pub program_path: PathBuf,
}

/// Opt-in configuration for computer tools and the sandboxed bridge (`vsock:7003`, ADR 0038).
/// OFF by default (`BootPlan::host_build == None`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostBuildPlan {
    pub enabled: bool,
    pub mode: HostBuildMode,
    pub profile_id: String,
    pub enabled_tools: Vec<EnabledToolPlan>,
    pub read_roots: Vec<PathBuf>,
    pub permissions_path: PathBuf,
    pub projects: BTreeMap<String, PathBuf>,
    pub trust_store_path: PathBuf,
    pub anclav_home: PathBuf,
    pub scratch_root: PathBuf,
    pub host_home: PathBuf,
    pub host_username: String,
    pub host_hostname: String,
    pub extra_readonly_roots: Vec<PathBuf>,
    pub developer_dir: Option<PathBuf>,
    pub cargo_home_readonly: Option<PathBuf>,
    pub rustup_home_readonly: Option<PathBuf>,
    pub tool_search_path: Option<String>,
}
