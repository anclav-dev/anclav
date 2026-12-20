//! Projects that start in the machine (ADR 0006): the folders of `~/work` no
//! project syncs yet, shown in the profile's «Projects» as only in the machine,
//! and «Save on this computer» for one of them (or for a folder elsewhere in the
//! machine, first moved to `~/work/<name>`): a new folder here, bound as a
//! project, whose first sync brings the machine's files.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use anclav_app::{MachineFolder, ProjectOptions, RuntimeStatus, project_name};
use anclav_domain::{GuestPath, Profile, ProfileId, ProjectName};
use anclav_store_fs::Layout;
use rand::rng;
use serde::Serialize;
use crate::AppHandle;

use crate::Shared;
use crate::error::{Code, CommandError, CommandResult};
use crate::files::guest_path;
use crate::off_main;
use crate::project_views::ProjectView;
use crate::projects;

/// The folder of the home that holds each profile's saved projects by default.
const SAVED_ROOT: &str = "anclav";

/// A folder of the machine that can become a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineFolderView {
    /// Where it is in the machine.
    pub path: String,
    /// The project's name: the folder's own, or spelled as a project's.
    pub project: String,
}

/// What «Save on this computer» does for one folder of the machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavePlan {
    pub path: String,
    pub project: String,
    /// Where it goes in the machine when it is not there yet: `~/work/<name>`.
    pub moves_to: Option<String>,
    /// The folder on this computer that holds it unless another is chosen, as
    /// the person reads it (`~/anclav/<profile>`).
    pub place: String,
}

/// The profile's projects: their roots in the machine stay as they are.
pub(crate) fn bound(profile: &Profile) -> Vec<ProjectName> {
    profile.projects.iter().map(|p| p.name.clone()).collect()
}

/// `path` as the person reads it: the home as `~`.
fn shown(path: &Path, home: &Path) -> String {
    path.strip_prefix(home).map_or_else(
        |_| path.display().to_string(),
        |rest| format!("~/{}", rest.display()),
    )
}

/// The folder on this computer a profile's saved projects go to by default.
fn default_place(home: &Path, id: &ProfileId) -> PathBuf {
    home.join(SAVED_ROOT).join(id.as_str())
}

/// The project a folder of the machine becomes: the name `~/work` listed for
/// it, or one free among the projects and the folders `~/work` holds already.
fn project_for(
    listed: Vec<MachineFolder>,
    from: &GuestPath,
    mut taken: Vec<ProjectName>,
) -> CommandResult<ProjectName> {
    if let Some(f) = listed.iter().find(|f| &f.path == from) {
        return Ok(f.project.clone());
    }
    let name = from.name().ok_or_else(|| CommandError::new(Code::FileName))?;
    let in_work: Vec<String> = listed
        .iter()
        .filter_map(|f| f.path.name().map(|n| n.as_str().to_owned()))
        .collect();
    taken.extend(listed.into_iter().map(|f| f.project));
    Ok(project_name(name.as_str(), |n| {
        taken.contains(n) || in_work.iter().any(|w| w == n.as_str())
    }))
}

fn plan(
    shared: &Shared,
    id: &str,
    path: &str,
) -> CommandResult<(Profile, GuestPath, ProjectName, GuestPath)> {
    let profile = shared.core.profile(id)?;
    let from = guest_path(path)?;
    let files = shared.core.files();
    files.may_become_project(&profile.id, &from, &bound(&profile))?;
    let listed = files.work_folders(&profile.id, &bound(&profile))?;
    let project = project_for(listed, &from, bound(&profile))?;
    let work = files.work(&profile.id)?;
    Ok((profile, from, project, work))
}

/// Where the folder goes in the machine unless it is `~/work/<project>` already:
/// from elsewhere, or renamed in `~/work` (`My App` → `My-App`, a taken name).
fn moves_to(from: &GuestPath, work: &GuestPath, project: &ProjectName) -> Option<String> {
    let stays =
        from.parent().as_ref() == Some(work) && from.name().is_some_and(|n| n.as_str() == project.as_str());
    (!stays).then(|| format!("~/work/{project}"))
}

/// A new, empty folder `name` in `parent` (made when missing), or one there that
/// is empty; true when it was made here. One that holds anything is refused.
fn empty_folder(parent: &Path, name: &ProjectName) -> CommandResult<(PathBuf, bool)> {
    fs::create_dir_all(parent)?;
    let target = parent.join(name.as_str());
    match fs::create_dir(&target) {
        Ok(()) => Ok((target, true)),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            let empty = fs::symlink_metadata(&target)?.is_dir() && fs::read_dir(&target)?.next().is_none();
            if empty {
                Ok((target, false))
            } else {
                Err(CommandError::new(Code::ProjectFolderUsed).with("folder", target.display()))
            }
        }
        Err(e) => Err(e.into()),
    }
}

/// The machine's `~/work` folders no project syncs; none while it is stopped.
#[tauri::command]
pub async fn machine_folders(app: AppHandle, id: String) -> CommandResult<Vec<MachineFolderView>> {
    off_main::run(app, move |_, shared| {
        let profile = shared.core.profile(&id)?;
        let status = shared.core.machines().status(&profile.id)?;
        if !matches!(status, RuntimeStatus::Running { .. }) {
            return Ok(Vec::new());
        }
        let found = shared.core.files().work_folders(&profile.id, &bound(&profile))?;
        Ok(found
            .into_iter()
            .map(|f| MachineFolderView {
                path: f.path.as_str().to_owned(),
                project: f.project.to_string(),
            })
            .collect())
    })
    .await
}

/// What saving the machine's folder `path` on this computer would do.
#[tauri::command]
pub async fn plan_machine_project(app: AppHandle, id: String, path: String) -> CommandResult<SavePlan> {
    off_main::run(app, move |_, shared| {
        let (profile, from, project, work) = plan(shared, &id, &path)?;
        let home = Layout::user_home()?;
        Ok(SavePlan {
            path: from.as_str().to_owned(),
            moves_to: moves_to(&from, &work, &project),
            project: project.to_string(),
            place: shown(&default_place(&home, &profile.id), &home),
        })
    })
    .await
}

/// Saves the machine's folder `path` on this computer: in `parent` (a token
/// `choose_host_dir` gave) or the profile's default place, as a new folder of the
/// project's name, bound to `~/work/<name>` (where the folder is moved first
/// when it is elsewhere). The folder made here goes again when a later step fails.
#[tauri::command]
pub async fn save_machine_project(
    app: AppHandle,
    id: String,
    path: String,
    parent: Option<String>,
) -> CommandResult<Vec<ProjectView>> {
    off_main::run(app, move |app, shared| {
        let (profile, from, project, _) = plan(shared, &id, &path)?;
        let home = Layout::user_home()?;
        let parent = match parent {
            Some(token) => shared
                .chosen
                .take(&token)
                .ok_or_else(|| CommandError::new(Code::ChooseFolderAgain))?,
            None => default_place(&home, &profile.id),
        };
        let (target, made) = empty_folder(&parent, &project)?;
        let saved = bind(shared, &profile, &from, &project, &target);
        if saved.is_err() && made {
            // Only while still empty: nothing of the person's goes.
            let _ = fs::remove_dir(&target);
        }
        projects::changed(app, shared, &saved?)
    })
    .await
}

/// The folder in the machine to `~/work/<name>`, then the binding; checked as a
/// folder the person picked. A failed binding puts the machine's folder back.
fn bind(
    shared: &Shared,
    profile: &Profile,
    from: &GuestPath,
    project: &ProjectName,
    target: &Path,
) -> CommandResult<Profile> {
    let folder = shared.core.layout.project_folder(target)?;
    let guard = shared.core.layout.folder_guard().map_err(CommandError::failed)?;
    crate::dir_picker::check_allowed_dir(&folder, &guard)?;
    let files = shared.core.files();
    Ok(
        files.into_work_then(&profile.id, from, project, &bound(profile), || {
            let options = ProjectOptions {
                name: Some(project.as_str()),
                ignore: Vec::new(),
                allow_private_keys: false,
                keep_git_identity: false,
                guard: &guard,
            };
            shared
                .core
                .profile_service()
                .add_project(&profile.id, folder, options, &mut rng())
        })?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(n: &str) -> ProjectName {
        ProjectName::try_from(n.to_owned()).unwrap()
    }

    #[test]
    fn a_new_folder_is_made_an_empty_one_is_taken_and_a_used_one_refused() {
        let dir = tempfile::tempdir().unwrap();
        let place = dir.path().join("anclav/client-a");
        let (made, fresh) = empty_folder(&place, &name("app")).unwrap();
        assert_eq!((made.as_path(), fresh), (place.join("app").as_path(), true));
        let (again, fresh) = empty_folder(&place, &name("app")).unwrap();
        assert_eq!((again, fresh), (made.clone(), false));
        fs::write(made.join("README.md"), "kept").unwrap();
        let used = empty_folder(&place, &name("app")).unwrap_err();
        assert_eq!(used.code, Code::ProjectFolderUsed);
        assert_eq!(fs::read_to_string(made.join("README.md")).unwrap(), "kept");
    }

    #[test]
    fn a_folder_from_elsewhere_gets_a_name_free_in_work_too() {
        let g = |p: &str| GuestPath::try_from(p).unwrap();
        let listed = vec![MachineFolder {
            path: g("/home/dev/work/app"),
            project: name("app"),
        }];
        let own = project_for(listed.clone(), &g("/home/dev/work/app"), vec![]).unwrap();
        assert_eq!(own, name("app"));
        let other = project_for(listed, &g("/home/dev/code/app"), vec![name("site")]).unwrap();
        assert_eq!(other, name("app-2"));
    }

    #[test]
    fn the_plan_says_when_the_folder_moves_or_is_renamed_in_the_machine() {
        let g = |p: &str| GuestPath::try_from(p).unwrap();
        let work = g("/home/dev/work");
        assert_eq!(moves_to(&g("/home/dev/work/app"), &work, &name("app")), None);
        assert_eq!(
            moves_to(&g("/home/dev/work/My App"), &work, &name("My-App")),
            Some("~/work/My-App".to_owned())
        );
        assert_eq!(
            moves_to(&g("/home/dev/code/app"), &work, &name("app")),
            Some("~/work/app".to_owned())
        );
    }

    #[test]
    fn places_read_from_the_home() {
        let home = Path::new("/Users/me");
        let id = ProfileId::try_from("client-a".to_owned()).unwrap();
        assert_eq!(shown(&default_place(home, &id), home), "~/anclav/client-a");
        assert_eq!(shown(Path::new("/Volumes/x/app"), home), "/Volumes/x/app");
    }
}
