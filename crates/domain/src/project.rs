//! A project: a folder on the host kept in two-way sync with `~/work/<name>` in the
//! profile's machine while it runs (ADR 0005).

use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::spelling;

#[path = "project_guard.rs"]
mod guard;
pub use guard::FolderGuard;

/// The guest folder that holds the projects, under the user's home.
pub const GUEST_WORK_DIR: &str = "work";
const NAME_MAX: usize = 64;
/// A folder whose name leaves nothing to spell (`---`).
const FALLBACK_NAME: &str = "project";

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ProjectError {
    #[error("a project name is 1–64 letters, digits, '.', '_' or '-', not starting with '.'")]
    BadName,
    #[error("the project's folder must be an absolute path")]
    NotAbsolute,
    #[error("an ignore pattern is a name, `*.ext` or `prefix*`, without '/'")]
    BadPattern,
    #[error("profile has a project named {0} already")]
    NameTaken(String),
    #[error("{0} is inside, or holds, the folder of project {1}")]
    Overlaps(String, String),
    #[error("profile has no project named {0}")]
    NotFound(String),
    #[error("{0} is not a path inside the project")]
    NotInProject(String),
    #[error("{0} cannot be a project: {1}")]
    Forbidden(String, Forbidden),
}

/// Why a folder can never be a project's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Forbidden {
    /// It is the home folder or holds it.
    Home,
    /// It is, holds or is inside Anclav's own data.
    OwnData,
    /// It is inside a hidden folder of the home (`~/.ssh` …) or `~/Library`.
    KeysOrSystem,
    /// MCP project sync only accepts folders strictly inside `$HOME`.
    OutsideHome,
    /// MCP project sync refuses personal macOS folders (`Desktop`, `Documents`, etc.).
    PersonalFolder,
}

impl fmt::Display for Forbidden {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Home => "it holds the whole home folder",
            Self::OwnData => "it is or holds anclav's own data",
            Self::KeysOrSystem => "it holds keys or the system's data",
            Self::OutsideHome => "MCP project sync only allows folders inside the home directory",
            Self::PersonalFolder => {
                "MCP cannot sync personal folders (Desktop, Documents, Downloads, Pictures, Movies, Music)"
            }
        })
    }
}

/// The project's folder name in the guest.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ProjectName(String);

impl ProjectName {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// A name from a folder's name, spelled like a profile id (`Проект` →
    /// `Proekt`): letters, digits and `._-` kept, other runs as one '-', `-2`,
    /// `-3`… while `taken`; `project` when nothing is left of it (`---`).
    pub fn from_folder(folder: &Path, taken: impl Fn(&ProjectName) -> bool) -> Self {
        let raw = folder
            .file_name()
            .map(|n| n.to_string_lossy())
            .unwrap_or_default();
        let kept = spelling::dashed(&spelling::ascii(&raw), |c| {
            c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')
        });
        let base = kept.trim_start_matches(['.', '-']);
        let base = if base.is_empty() { FALLBACK_NAME } else { base };
        let name = spelling::first_free(base, NAME_MAX, |n| taken(&Self(n.to_owned())));
        Self::try_from(name).unwrap_or_else(|_| unreachable!("a spelled name is a valid project name"))
    }
}

impl TryFrom<String> for ProjectName {
    type Error = ProjectError;
    fn try_from(s: String) -> Result<Self, ProjectError> {
        let ok = (1..=NAME_MAX).contains(&s.len())
            && !s.starts_with('.')
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
        if ok {
            Ok(Self(s))
        } else {
            Err(ProjectError::BadName)
        }
    }
}

impl From<ProjectName> for String {
    fn from(n: ProjectName) -> Self {
        n.0
    }
}

impl fmt::Display for ProjectName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub name: ProjectName,
    /// The folder on the host (absolute).
    pub host_path: PathBuf,
    /// Names ignored besides the fixed list (build outputs, the Mac's litter).
    #[serde(default)]
    pub ignore: Vec<String>,
    /// New for every binding: a project removed and added again starts afresh.
    pub binding: String,
    /// Files holding a private key (`-----BEGIN … PRIVATE KEY-----`) are copied into
    /// the machine too; by default they stay on the Mac.
    #[serde(default)]
    pub allow_private_keys: bool,
    #[serde(default)]
    pub limits: SyncLimits,
    /// The repository's `[user]` (the person's name and email) goes into the
    /// machine; by default its agents commit as the machine's own identity.
    #[serde(default)]
    pub keep_git_identity: bool,
}

const GIB: u64 = 1024 * 1024 * 1024;

/// A project's size limits, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncLimits {
    /// A larger file is not synced either way (and never fills the machine's disk).
    pub max_file: u64,
    /// Above this on either side, nothing more is copied.
    pub max_total: u64,
    /// Nothing is written to the Mac when its volume has less free space.
    pub min_free: u64,
}

impl Default for SyncLimits {
    fn default() -> Self {
        Self {
            max_file: 2 * GIB,
            max_total: 50 * GIB,
            min_free: 5 * GIB,
        }
    }
}

impl Project {
    /// Keep the host folder's identity across guest disk restores. Only the
    /// suffix changes, even when the same snapshot is restored repeatedly.
    pub fn binding_after_restore(binding: &str, generation: u64) -> String {
        format!("{}:restore:{generation:016x}", Self::binding_id(binding))
    }

    /// The original folder binding, without the guest disk generation.
    pub fn binding_id(binding: &str) -> &str {
        binding.split_once(":restore:").map_or(binding, |(id, _)| id)
    }

    pub fn new(
        name: ProjectName,
        host_path: PathBuf,
        ignore: Vec<String>,
        binding: String,
    ) -> Result<Self, ProjectError> {
        if !host_path.is_absolute() {
            return Err(ProjectError::NotAbsolute);
        }
        if ignore
            .iter()
            .any(|p| p.is_empty() || p.contains('/') || p.contains('\0'))
        {
            return Err(ProjectError::BadPattern);
        }
        Ok(Self {
            name,
            host_path,
            ignore,
            binding,
            allow_private_keys: false,
            limits: SyncLimits::default(),
            keep_git_identity: false,
        })
    }

    /// The folder in the guest (or on a Direct VPS server) of `user`.
    pub fn guest_path(&self, user: &str) -> String {
        format!("{}/{GUEST_WORK_DIR}/{}", crate::names::home_dir(user), self.name)
    }

    /// Whether this project's folder is `other`'s, inside it, or holds it.
    pub fn overlaps(&self, other: &Path) -> bool {
        self.host_path.starts_with(other) || other.starts_with(&self.host_path)
    }
}

/// Adds `project` to `projects`, refusing a taken name or an overlapping folder.
pub fn add_project(projects: &mut Vec<Project>, project: Project) -> Result<(), ProjectError> {
    for p in projects.iter() {
        if p.name == project.name {
            return Err(ProjectError::NameTaken(p.name.to_string()));
        }
        if p.overlaps(&project.host_path) {
            return Err(ProjectError::Overlaps(
                project.host_path.display().to_string(),
                p.name.to_string(),
            ));
        }
    }
    projects.push(project);
    Ok(())
}

#[cfg(test)]
#[path = "project_tests.rs"]
mod tests;
