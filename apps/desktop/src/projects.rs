//! Projects: folders on the Mac kept in sync with `~/work/<name>` in a profile's
//! machine while it runs (ADR 0006). The same use cases `anclav project` runs; a
//! running machine gets a changed list at once. Removing a project only unbinds
//! it: both folders stay as they are.

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use anclav_app::{HostBuildTrustStore, ProjectOptions};
use anclav_domain::{Profile, ProfileId, ProjectName};
use rand::{Rng, rng};
use serde::Serialize;
use tauri::AppHandle;

use crate::Shared;
use crate::core::Core;
use crate::dialogs;
use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;
use crate::profile_rows::Scope;
use crate::project_views::{self, ProjectView};

/// Folders the person picked and has not added yet; more are not kept (each
/// pick replaces the dialog's folder, so only the last one or two matter).
const CHOSEN_KEPT: usize = 8;

/// A folder picked for a new project, and the name it would get.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderChoice {
    /// What `add_project` takes: the folder stays here, so the page can bind
    /// only a folder the person picked in the system's panel.
    pub token: String,
    /// Shown, never sent back.
    pub path: String,
    /// The folder's name made a project name; empty when none can be made of it.
    pub name: String,
}

/// Every reported file of a project, for the page's «Show all».
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectFiles {
    pub conflicts: Vec<String>,
    pub held_back: Vec<String>,
    pub guest_kept: Vec<String>,
    pub to_review: Vec<String>,
}

/// Folders picked in the panel, by the one-time token the page got for each.
#[derive(Debug, Default)]
pub struct Chosen(Mutex<Vec<(String, PathBuf)>>);

impl Chosen {
    pub(crate) fn remember(&self, folder: PathBuf) -> String {
        let token = format!("{:032x}", rng().random::<u128>());
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if all.len() >= CHOSEN_KEPT {
            all.remove(0);
        }
        all.push((token.clone(), folder));
        token
    }

    /// The folder `token` stands for, once.
    fn take(&self, token: &str) -> Option<PathBuf> {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let at = all.iter().position(|(t, _)| t == token)?;
        Some(all.remove(at).1)
    }
}

/// Mints a one-time token for a validated host project folder and suggests a
/// free project name among `id`'s projects.
pub(crate) fn remember_project_folder(
    shared: &Shared,
    id: &str,
    real: PathBuf,
) -> CommandResult<FolderChoice> {
    let projects = shared.core.profile(id)?.projects;
    let name = ProjectName::from_folder(&real, |n| projects.iter().any(|p| &p.name == n)).into();
    Ok(FolderChoice {
        path: real.display().to_string(),
        token: shared.chosen.remember(real),
        name,
    })
}

fn views(shared: &Shared, profile: &Profile) -> CommandResult<Vec<ProjectView>> {
    let status = shared.core.machines().status(&profile.id)?;
    Ok(project_views::projects(profile, &status))
}

/// After a change: a running machine syncs the new list now, the page hears of it.
fn changed(app: &AppHandle, shared: &Shared, profile: &Profile) -> CommandResult<Vec<ProjectView>> {
    shared.core.machines().update_projects(&profile.id)?;
    shared
        .machines
        .publish(app, &shared.core, &Scope::one(profile.id.as_str()));
    views(shared, profile)
}

/// Trimmed, without empty entries.
fn patterns(ignore: Vec<String>) -> Vec<String> {
    ignore
        .into_iter()
        .map(|p| p.trim().to_owned())
        .filter(|p| !p.is_empty())
        .collect()
}

#[tauri::command]
pub async fn list_projects(app: AppHandle, id: String) -> CommandResult<Vec<ProjectView>> {
    off_main::run(app, move |_, shared| views(shared, &shared.core.profile(&id)?)).await
}

/// Asks for a folder; `None`: the person closed the panel. A folder that cannot be
/// a project is refused here already, before the name is asked for.
#[tauri::command]
pub async fn choose_project_folder(app: AppHandle, id: String) -> CommandResult<Option<FolderChoice>> {
    let Some(path) = dialogs::pick_folder(&app, "Project folder").await else {
        return Ok(None);
    };
    off_main::run(app, move |_, shared| {
        let real = shared.core.layout.project_folder(&path)?;
        let guard = shared.core.layout.folder_guard().map_err(CommandError::failed)?;
        crate::dir_picker::check_allowed_dir(&real, &guard)?;
        Ok(Some(remember_project_folder(shared, &id, real)?))
    })
    .await
}

/// `folder`: the token [`choose_project_folder`] gave. `name`: empty or none
/// takes the folder's.
#[tauri::command]
pub async fn add_project(
    app: AppHandle,
    id: String,
    folder: String,
    name: Option<String>,
    ignore: Vec<String>,
) -> CommandResult<Vec<ProjectView>> {
    off_main::run(app, move |app, shared| {
        let profile = shared.core.profile(&id)?;
        let picked = shared
            .chosen
            .take(&folder)
            .ok_or_else(|| CommandError::new(Code::ChooseFolderAgain))?;
        // Checked again: the folder may have moved or been replaced since it was picked.
        let folder = shared.core.layout.project_folder(&picked)?;
        let guard = shared.core.layout.folder_guard().map_err(CommandError::failed)?;
        crate::dir_picker::check_allowed_dir(&folder, &guard)?;
        let name = name.map(|n| n.trim().to_owned()).filter(|n| !n.is_empty());
        let options = ProjectOptions {
            name: name.as_deref(),
            ignore: patterns(ignore),
            allow_private_keys: false,
            keep_git_identity: false,
            guard: &guard,
        };
        let profile = shared
            .core
            .profile_service()
            .add_project(&profile.id, folder, options, &mut rng())?;
        changed(app, shared, &profile)
    })
    .await
}

fn revoke_project_host_build_trust(core: &Core, id: &ProfileId, name: &str) -> CommandResult<()> {
    let _lock = core.host_build_trust.lock()?;
    core.host_build_trust.revoke(id, name)?;
    Ok(())
}

/// Unbinds `name` from `id` and revokes its host-build trust approval outside `profile_lock`.
fn remove_project_in_core(core: &Core, id: &str, name: &str) -> CommandResult<(Profile, CommandResult<()>)> {
    let profile = core.profile(id)?;
    let profile = core.profile_service().remove_project(&profile.id, name)?;
    let trust_result = revoke_project_host_build_trust(core, &profile.id, name);
    Ok((profile, trust_result))
}

/// Stops syncing the project; nothing is deleted on either side.
#[tauri::command]
pub async fn remove_project(app: AppHandle, id: String, name: String) -> CommandResult<Vec<ProjectView>> {
    off_main::run(app, move |app, shared| {
        let (profile, trust_result) = remove_project_in_core(&shared.core, &id, &name)?;
        let views = changed(app, shared, &profile)?;
        trust_result?;
        Ok(views)
    })
    .await
}

/// Every file the project's sync reported (the status lists only the first few).
#[tauri::command]
pub async fn project_files(app: AppHandle, id: String, name: String) -> CommandResult<ProjectFiles> {
    off_main::run(app, move |_, shared| files(shared, &id, &name)).await
}

/// From a machine that cannot tell the whole list, the ones its status has.
fn files(shared: &Shared, id: &str, name: &str) -> CommandResult<ProjectFiles> {
    let profile = shared.core.profile(id)?;
    let project = project_views::find(&profile, name)?;
    let machines = shared.core.machines();
    if let Some(full) = machines.project_report(&profile.id, name)? {
        return Ok(ProjectFiles {
            conflicts: full.conflicts,
            held_back: full.held_back,
            guest_kept: full.guest_kept,
            to_review: full.to_review.into_iter().map(|f| f.path).collect(),
        });
    }
    let view = project_views::project(&profile, project, &machines.status(&profile.id)?);
    Ok(ProjectFiles {
        conflicts: view.conflicts,
        held_back: view.held_back,
        guest_kept: view.guest_kept,
        to_review: view.to_review,
    })
}

/// Shows the project's folder in Finder, or a file the sync reported in it.
#[tauri::command]
pub async fn reveal_project(
    app: AppHandle,
    id: String,
    name: String,
    file: Option<String>,
) -> CommandResult<()> {
    off_main::run(app, move |_, shared| {
        let profile = shared.core.profile(&id)?;
        let project = project_views::find(&profile, &name)?;
        let mut reported = Vec::new();
        if let Some(file) = &file {
            let all = files(shared, &id, &name)?;
            reported = all.conflicts.into_iter().chain(all.held_back).collect();
            reported.retain(|f| f == file);
        }
        let target = project_views::reveal_target(&project.host_path, &reported, file.as_deref())?;
        if !project_views::reveal_command(&target).status()?.success() {
            return Err(CommandError::new(Code::FinderFailed)
                .with("detail", format!("Finder could not show {}", target.display())));
        }
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignore_patterns_are_trimmed_and_blank_ones_dropped() {
        let given = vec![" *.log ".into(), String::new(), "dist".into(), "  ".into()];
        assert_eq!(patterns(given), ["*.log", "dist"]);
    }

    #[test]
    fn a_picked_folder_is_added_by_its_token_once_and_nothing_else_is() {
        let chosen = Chosen::default();
        let token = chosen.remember("/Users/me/code/app".into());
        assert_eq!(chosen.take("/Users/me/code/app"), None);
        assert_eq!(chosen.take("not-a-token"), None);
        assert_eq!(chosen.take(&token), Some(PathBuf::from("/Users/me/code/app")));
        assert_eq!(chosen.take(&token), None);
        // Only the last few picks are kept.
        let first = chosen.remember("/a".into());
        for i in 0..CHOSEN_KEPT {
            chosen.remember(format!("/b{i}").into());
        }
        assert_eq!(chosen.take(&first), None);
    }

    #[test]
    fn a_folder_choice_serializes_with_the_names_the_page_reads() {
        let c = FolderChoice {
            token: "t".into(),
            path: "/Users/me/code/My App".into(),
            name: "My-App".into(),
        };
        let json = serde_json::to_value(c).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"token": "t", "path": "/Users/me/code/My App", "name": "My-App"})
        );
    }

    #[test]
    fn remove_project_revokes_only_the_removed_projects_host_build_trust() {
        use rand::SeedableRng;

        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let fake_home = dir.path().join("home");
        let app_dir = dir.path().join("app");
        let tool_dir = dir.path().join("tool");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(&fake_home).unwrap();
        std::fs::create_dir_all(&app_dir).unwrap();
        std::fs::create_dir_all(&tool_dir).unwrap();

        let layout = anclav_store_fs::Layout::new(&data);
        let vault =
            anclav_store_fs::Vault::for_tests(&layout, anclav_store_fs::ProgramDirs::only(Vec::new()));
        let core = Core::new(layout, vault, PathBuf::new(), PathBuf::new());
        let mut rng = rand::rngs::StdRng::seed_from_u64(11);
        let profile = core.profile_service().create("dev", &mut rng).unwrap();
        let other = core.profile_service().create("other", &mut rng).unwrap();
        let guard = anclav_domain::FolderGuard {
            home: fake_home.canonicalize().unwrap(),
            data_dir: data.canonicalize().unwrap(),
        };
        for (folder, name) in [(&app_dir, "app"), (&tool_dir, "tool")] {
            core.profile_service()
                .add_project(
                    &profile.id,
                    folder.canonicalize().unwrap(),
                    ProjectOptions {
                        name: Some(name),
                        ignore: vec![],
                        allow_private_keys: false,
                        keep_git_identity: false,
                        guard: &guard,
                    },
                    &mut rng,
                )
                .unwrap();
        }

        let digest_a = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let digest_b = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
        let approval = |digest: &str| anclav_app::HostBuildApproval {
            digest: digest.to_owned(),
            approved_at: 1_733_976_309,
            scripts: std::collections::BTreeMap::new(),
        };
        {
            let _lock = core.host_build_trust.lock().unwrap();
            core.host_build_trust
                .set(&profile.id, "app", &approval(digest_a))
                .unwrap();
            core.host_build_trust
                .set(&profile.id, "tool", &approval(digest_b))
                .unwrap();
            core.host_build_trust
                .set(&other.id, "app", &approval(digest_b))
                .unwrap();
        }

        let (updated, trust_result) = remove_project_in_core(&core, profile.id.as_str(), "app").unwrap();
        trust_result.unwrap();
        assert_eq!(updated.projects.len(), 1);
        assert_eq!(updated.projects[0].name.as_str(), "tool");

        assert!(core.host_build_trust.get(&profile.id, "app").unwrap().is_none());
        assert_eq!(
            core.host_build_trust
                .get(&profile.id, "tool")
                .unwrap()
                .map(|a| a.digest),
            Some(digest_b.to_owned())
        );
        assert_eq!(
            core.host_build_trust
                .get(&other.id, "app")
                .unwrap()
                .map(|a| a.digest),
            Some(digest_b.to_owned())
        );

        // Removing a missing project fails before touching remaining trust entries.
        assert!(remove_project_in_core(&core, profile.id.as_str(), "missing").is_err());
        assert!(core.host_build_trust.get(&profile.id, "tool").unwrap().is_some());
    }
}
