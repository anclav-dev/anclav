//! A profile's projects as the page reads them (mirrors `ProjectView` in
//! `web/src/shared/api-types.ts`): the binding from the profile, how its sync
//! stands from the running machine's status.

use std::path::{Component, Path, PathBuf};
use std::process::Command;

use anclav_app::{MachinePhase, ProjectSync, RuntimeStatus};
use anclav_domain::{Failure, Profile, Project, SyncReport};
use serde::Serialize;

use crate::error::{Code, CommandError};
use crate::error_codes::fault;

/// Where a project's sync is, in the words the page shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SyncState {
    /// The machine is not running (or is stopping): nothing syncs.
    Off,
    /// The machine starts, or runs and the first cycle has not finished.
    Starting,
    Syncing,
    Synced,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectView {
    pub name: String,
    pub host_path: String,
    pub guest_path: String,
    pub ignore: Vec<String>,
    pub state: SyncState,
    /// Changes still to make.
    pub pending: usize,
    /// Files both sides agree on (0 until the first cycle).
    pub files: usize,
    /// Conflict copies, relative to the folder: the first few of
    /// [`ProjectView::conflict_count`] (`project_files` lists them all).
    pub conflicts: Vec<String>,
    pub conflict_count: usize,
    /// Files kept on this computer because they name its home folder: the
    /// first few.
    pub held_back: Vec<String>,
    pub held_back_count: usize,
    /// The machine's own versions of files only this computer gives (git
    /// config, hooks), kept in the machine: the first few. Nothing of them is
    /// on this computer to show.
    pub guest_kept: Vec<String>,
    pub guest_kept_count: usize,
    /// Files the machine changed that tools on the Mac run unasked: they wait
    /// for the person to look at them and accept. The first few.
    pub to_review: Vec<String>,
    pub to_review_count: usize,
    pub not_synced: usize,
    /// Files the machine changed that come from this computer only (editor
    /// settings): its changes were undone.
    pub put_back: usize,
    /// Why the sync does not run as it should: a code the page words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<CommandError>,
}

/// What the machine says of one project's sync.
enum Sync<'a> {
    Stopped,
    /// The machine failed; its error says why.
    MachineFailed(Option<&'a Failure>),
    /// Starting, or running before the project's first cycle.
    Waiting,
    Reported(&'a SyncReport),
}

impl Sync<'_> {
    fn of<'a>(status: &'a RuntimeStatus, name: &str) -> Sync<'a> {
        match status {
            RuntimeStatus::Stopped { error: Some(e), .. } => Sync::MachineFailed(Some(e)),
            RuntimeStatus::Stopped { .. } => Sync::Stopped,
            RuntimeStatus::Running {
                phase,
                error,
                projects,
                ..
            } => match phase {
                MachinePhase::Failed => Sync::MachineFailed(error.as_ref()),
                MachinePhase::Stopping => Sync::Stopped,
                MachinePhase::Booting | MachinePhase::Applied => Sync::Waiting,
                MachinePhase::Ready => projects
                    .iter()
                    .find(|p: &&ProjectSync| p.name == name)
                    .and_then(|p| p.report.as_ref())
                    .map_or(Sync::Waiting, Sync::Reported),
            },
        }
    }

    fn state(&self) -> SyncState {
        match self {
            Sync::Stopped => SyncState::Off,
            Sync::Waiting => SyncState::Starting,
            Sync::MachineFailed(_) => SyncState::Error,
            Sync::Reported(r) if r.error.is_some() => SyncState::Error,
            Sync::Reported(r) if r.pending > 0 => SyncState::Syncing,
            Sync::Reported(_) => SyncState::Synced,
        }
    }

    fn report(&self) -> SyncReport {
        match self {
            Sync::Reported(r) => r.capped(),
            Sync::MachineFailed(_) | Sync::Stopped | Sync::Waiting => SyncReport::default(),
        }
    }

    /// Why it does not run as it should: the machine's failure, or the sync's.
    fn error(&self) -> Option<CommandError> {
        match self {
            Sync::MachineFailed(None) => Some(CommandError::new(Code::MachineFailed)),
            Sync::MachineFailed(Some(f)) => Some(fault(f, Code::MachineFailed)),
            Sync::Reported(r) => r.failure().map(|f| fault(&f, Code::SyncFailed)),
            Sync::Stopped | Sync::Waiting => None,
        }
    }
}

pub fn project(profile: &Profile, p: &Project, status: &RuntimeStatus) -> ProjectView {
    let sync = Sync::of(status, p.name.as_str());
    let r = sync.report();
    ProjectView {
        name: p.name.to_string(),
        host_path: p.host_path.display().to_string(),
        guest_path: p.guest_path(status.identity(profile).user.as_str()),
        ignore: p.ignore.clone(),
        state: sync.state(),
        pending: r.pending,
        files: r.files,
        conflict_count: r.conflicts_total(),
        held_back_count: r.held_back_total(),
        guest_kept_count: r.guest_kept_total(),
        to_review_count: r.review_total(),
        to_review: r.to_review.into_iter().map(|f| f.path).collect(),
        conflicts: r.conflicts,
        held_back: r.held_back,
        guest_kept: r.guest_kept,
        not_synced: r.not_synced,
        put_back: r.put_back,
        error: sync.error(),
    }
}

pub fn projects(profile: &Profile, status: &RuntimeStatus) -> Vec<ProjectView> {
    profile
        .projects
        .iter()
        .map(|p| project(profile, p, status))
        .collect()
}

pub fn find<'a>(profile: &'a Profile, name: &str) -> Result<&'a Project, CommandError> {
    profile
        .projects
        .iter()
        .find(|p| p.name.as_str() == name)
        .ok_or_else(|| CommandError::new(Code::ProjectNotFound).with("name", name))
}

/// Finder cannot be pointed there: the page asked for a file the sync did not report.
fn not_found(detail: String) -> CommandError {
    CommandError::internal(detail)
}

/// A folder or file that was there and is not any more.
fn missing(path: &Path) -> CommandError {
    CommandError::new(Code::Missing).with("path", path.display())
}

/// What «Show in Finder» shows: the project's folder, or one of the files the
/// sync reported (`reported`: conflict copies, files held back). Only those,
/// and only inside the folder once links are resolved: the page cannot point
/// Finder anywhere else.
pub fn reveal_target(
    folder: &Path,
    reported: &[String],
    file: Option<&str>,
) -> Result<PathBuf, CommandError> {
    let folder = folder.canonicalize().map_err(|_| missing(folder))?;
    let Some(file) = file else {
        return Ok(folder);
    };
    let plain = Path::new(file)
        .components()
        .all(|c| matches!(c, Component::Normal(_)));
    if !plain || !reported.iter().any(|f| f == file) {
        return Err(not_found(format!("{file} is not a file the sync reported")));
    }
    let target = folder
        .join(file)
        .canonicalize()
        .map_err(|_| missing(&folder.join(file)))?;
    if !target.starts_with(&folder) {
        return Err(not_found(format!("{file} is outside the project's folder")));
    }
    Ok(target)
}

/// Shows `target` in the system's file manager and never opens it. macOS:
/// Finder's «reveal» (`open -R` selects it in its folder, so a folder named
/// `*.app` does not launch). Elsewhere: the folder that holds it, through
/// `xdg-open`, so a file is never handed to the application for its type.
pub fn reveal_command(target: &Path) -> Command {
    #[cfg(target_os = "macos")]
    {
        let mut open = Command::new("/usr/bin/open");
        open.arg("-R").arg(target);
        open
    }
    #[cfg(not(target_os = "macos"))]
    {
        let mut open = crate::host_program::command("xdg-open");
        open.arg(target.parent().unwrap_or(target));
        open
    }
}

/// [`reveal_command`] started for the person, without waiting for a file
/// manager to close ([`crate::host_program::launch`]).
pub fn reveal(target: &Path) -> Result<(), CommandError> {
    #[cfg(feature = "headless-daemon")]
    if let Some(res) = crate::headless_daemon::host_actions::try_reveal_path(target) {
        return res;
    }
    crate::host_program::launch(reveal_command(target), || {
        CommandError::new(Code::FinderFailed).with("detail", format!("could not show {}", target.display()))
    })
}

#[cfg(test)]
#[path = "project_views_tests.rs"]
mod tests;
