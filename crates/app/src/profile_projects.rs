//! Binding and unbinding host project folders for a profile.

use std::path::PathBuf;

use anclav_domain::{FolderGuard, Profile, ProfileId, Project, ProjectError, ProjectName, add_project};
use rand::Rng;

use super::{ProfileService, changed};
use crate::error::{AppError, StepExt};
use crate::ports::{HostInfo, ProfileStore, SecretVault};
use crate::stored::update;

/// How a project is added.
#[derive(Debug, Clone)]
pub struct ProjectOptions<'a> {
    /// The folder's name in the machine; the host folder's by default.
    pub name: Option<&'a str>,
    pub ignore: Vec<String>,
    pub allow_private_keys: bool,
    pub keep_git_identity: bool,
    /// Where a project folder may not be (the caller knows the home and data dir).
    pub guard: &'a FolderGuard,
}

impl<S: ProfileStore, H: HostInfo, V: SecretVault> ProfileService<'_, S, H, V> {
    /// Binds a host folder (absolute, checked by the caller) to `~/work/<name>`; the
    /// name defaults to the folder's.
    pub fn add_project(
        &self,
        id: &ProfileId,
        host_path: PathBuf,
        options: ProjectOptions<'_>,
        rng: &mut impl Rng,
    ) -> Result<Profile, AppError> {
        let ProjectOptions {
            name,
            ignore,
            allow_private_keys,
            keep_git_identity,
            guard,
        } = options;
        guard.check(&host_path)?;
        // A folder belongs to one profile: two machines writing it would undo each
        // other. Checked and bound under the claims' lock, so of two bindings of
        // one folder made at once (`anclav run <dir>` twice) only one is made.
        let _claiming = self
            .store
            .claims_lock()
            .step("wait for other profiles' changes")?;
        for other in self.list()?.iter().filter(|p| &p.id != id) {
            if let Some(p) = other.projects.iter().find(|p| p.overlaps(&host_path)) {
                return Err(ProjectError::Overlaps(
                    host_path.display().to_string(),
                    format!("{} of profile {}", p.name, other.id),
                )
                .into());
            }
        }
        let typed = name.map(|n| ProjectName::try_from(n.to_owned())).transpose()?;
        let binding = format!("{:016x}", rng.random::<u64>());
        changed(update(self.store, id, |profile| {
            // Made under the profile's lock, so it is unique among what is saved.
            let name = typed.unwrap_or_else(|| {
                ProjectName::from_folder(&host_path, |n| profile.projects.iter().any(|p| &p.name == n))
            });
            let mut project = Project::new(name, host_path, ignore, binding)?;
            project.allow_private_keys = allow_private_keys;
            project.keep_git_identity = keep_git_identity;
            add_project(&mut profile.projects, project)?;
            Ok(())
        }))
    }

    /// Unbinds a project; both folders stay as they are.
    pub fn remove_project(&self, id: &ProfileId, name: &str) -> Result<Profile, AppError> {
        changed(update(self.store, id, |profile| {
            let before = profile.projects.len();
            profile.projects.retain(|p| p.name.as_str() != name);
            if profile.projects.len() == before {
                return Err(ProjectError::NotFound(name.to_owned()).into());
            }
            Ok(())
        }))
    }
}
