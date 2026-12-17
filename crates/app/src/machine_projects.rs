//! Projects that start in the machine (ADR 0006): the folders of `~/work` no
//! project syncs yet, and a folder of the machine put at `~/work/<name>`, where
//! a project's sync finds it. Binding it to a folder on this computer is the
//! usual `add_project`; its first sync brings the machine's files here.

use std::path::Path;

use anclav_domain::{Entry, EntryKind, EntryName, FileRefusal, GuestPath, ProfileId, ProjectName};

use crate::error::AppError;
use crate::files::FileService;
use crate::ports::{HostFiles, MachineRuntime};

/// The folder of the user's home that holds the projects.
const WORK: &str = "work";

/// A folder of the machine that can become a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineFolder {
    /// Where it is in the machine.
    pub path: GuestPath,
    /// The project it would be: its own name when that is a project's name and
    /// free, else that name spelled as one (`My App` → `My-App`), free.
    pub project: ProjectName,
}

fn failed<E>(_: E) -> AppError {
    AppError::File(FileRefusal::Failed)
}

fn denied() -> AppError {
    AppError::File(FileRefusal::Denied)
}

/// `name` as a project's name: itself when it is one and not `taken`, else
/// spelled as one and free.
pub fn project_name(name: &str, taken: impl Fn(&ProjectName) -> bool) -> ProjectName {
    match ProjectName::try_from(name.to_owned()) {
        Ok(own) if !taken(&own) => own,
        _ => ProjectName::from_folder(Path::new(name), taken),
    }
}

fn is_bound(bound: &[ProjectName], name: &str) -> bool {
    bound.iter().any(|b| b.as_str() == name)
}

/// Where projects live: `~/work`, what holds it, or a project's own folder
/// (`~/work/<one of bound>`, `bound` being the profile's projects).
fn is_project_root(path: &GuestPath, work: &GuestPath, bound: &[ProjectName]) -> bool {
    work.within(path)
        || (path.parent().as_ref() == Some(work) && path.name().is_some_and(|n| is_bound(bound, n.as_str())))
}

impl<R: MachineRuntime, H: HostFiles> FileService<'_, R, H> {
    /// `~/work` of the machine's user.
    pub fn work(&self, id: &ProfileId) -> Result<GuestPath, AppError> {
        let name = EntryName::try_from(WORK).map_err(failed)?;
        self.home(id)?.join(&name).map_err(failed)
    }

    /// The folders of `~/work` that are not one of `bound` (the profile's
    /// projects), in the listing's order; hidden folders and links are left
    /// out. None while `~/work` is not there.
    pub fn work_folders(
        &self,
        id: &ProfileId,
        bound: &[ProjectName],
    ) -> Result<Vec<MachineFolder>, AppError> {
        let work = self.work(id)?;
        let listing = match self.list(id, work.clone()) {
            Err(AppError::File(FileRefusal::NotFound | FileRefusal::NotAFolder)) => return Ok(Vec::new()),
            other => other?,
        };
        let names: Vec<&str> = listing.entries.iter().map(|e| e.name.as_str()).collect();
        let mut taken: Vec<ProjectName> = bound.to_vec();
        let mut out = Vec::new();
        for e in &listing.entries {
            let name = e.name.as_str();
            if e.kind != EntryKind::Folder || e.link || name.starts_with('.') || is_bound(bound, name) {
                continue;
            }
            // Another folder's name is taken too: its own project may need it.
            let project = project_name(name, |n| {
                taken.contains(n) || names.iter().any(|other| *other != name && *other == n.as_str())
            });
            taken.push(project.clone());
            out.push(MachineFolder {
                path: work.join(&e.name).map_err(failed)?,
                project,
            });
        }
        Ok(out)
    }

    /// Refuses a folder of the machine that must not become a project: the
    /// home, `/`, `/tmp`, a project root (`is_project_root`) and anything
    /// inside a folder of `~/work` (moved, it would leave that project), and a
    /// link or a folder reached through one (it may really be a project's, or
    /// inside one).
    pub fn may_become_project(
        &self,
        id: &ProfileId,
        from: &GuestPath,
        bound: &[ProjectName],
    ) -> Result<(), AppError> {
        let home = self.home(id)?;
        let work = self.work(id)?;
        let inside_a_project = from.within(&work) && from.parent().as_ref() != Some(&work);
        if from.is_protected_root(&home) || inside_a_project || is_project_root(from, &work, bound) {
            return Err(denied());
        }
        let own = self.entry_of(id, from)?;
        if own.link {
            return Err(denied());
        }
        if own.kind != EntryKind::Folder {
            return Err(AppError::File(FileRefusal::NotAFolder));
        }
        self.no_link_above(id, from, &work)
    }

    /// Refuses renaming `path`, moving it away or removing it when it is a
    /// project root (`is_project_root`), or a folder of a root's name reached
    /// through a link (it may really be that root): the project's sync would
    /// see its files gone and remove them in its folder on this computer.
    /// What is inside a project changes freely.
    pub fn may_change(
        &self,
        id: &ProfileId,
        path: &GuestPath,
        bound: &[ProjectName],
    ) -> Result<(), AppError> {
        let work = self.work(id)?;
        if is_project_root(path, &work, bound) {
            return Err(denied());
        }
        // Through links the path keeps its own name only: any other name is
        // never a root's.
        let named_as_a_root = path
            .name()
            .is_some_and(|n| work.names().any(|w| w == n.as_str()) || is_bound(bound, n.as_str()));
        if named_as_a_root {
            self.no_link_above(id, path, &work)?;
        }
        Ok(())
    }

    /// `path`'s own entry in its folder's listing; refused when a listing cut
    /// short leaves it out (it cannot be told apart from a link).
    fn entry_of(&self, id: &ProfileId, path: &GuestPath) -> Result<Entry, AppError> {
        let (Some(up), Some(name)) = (path.parent(), path.name()) else {
            return Err(denied());
        };
        let listing = self.list(id, up)?;
        let more = listing.more;
        match listing.entries.into_iter().find(|e| e.name == name) {
            Some(e) => Ok(e),
            None if more == 0 => Err(AppError::File(FileRefusal::NotFound)),
            None => Err(denied()),
        }
    }

    /// Refuses `path` when a folder it is in is a link, up to `~/work` or what
    /// holds it: links on the way to `~/work` are the projects' own way and are
    /// left alone.
    fn no_link_above(&self, id: &ProfileId, path: &GuestPath, work: &GuestPath) -> Result<(), AppError> {
        let mut at = path.parent();
        while let Some(folder) = at {
            if work.within(&folder) {
                break;
            }
            if self.entry_of(id, &folder)?.link {
                return Err(denied());
            }
            at = folder.parent();
        }
        Ok(())
    }

    /// Puts the folder `from` at `~/work/<name>` (`~/work` made when missing)
    /// and says where it is; nothing moves when it is there already. Refused
    /// as [`Self::may_become_project`] says, `bound` being the profile's projects.
    pub fn into_work(
        &self,
        id: &ProfileId,
        from: &GuestPath,
        name: &ProjectName,
        bound: &[ProjectName],
    ) -> Result<GuestPath, AppError> {
        self.may_become_project(id, from, bound)?;
        let work = self.work(id)?;
        let to = work
            .join(&EntryName::try_from(name.as_str()).map_err(failed)?)
            .map_err(failed)?;
        if *from == to {
            return Ok(to);
        }
        match self.make_folder(id, work) {
            Ok(()) | Err(AppError::File(FileRefusal::Exists)) => {}
            Err(e) => return Err(e),
        }
        self.move_to(id, from.clone(), to.clone(), bound)?;
        Ok(to)
    }
    /// [`Self::into_work`], then `bind`; when `bind` fails, the folder goes
    /// back to where it was, so nothing in the machine changed.
    pub fn into_work_then<T>(
        &self,
        id: &ProfileId,
        from: &GuestPath,
        name: &ProjectName,
        bound: &[ProjectName],
        bind: impl FnOnce() -> Result<T, AppError>,
    ) -> Result<T, AppError> {
        let at = self.into_work(id, from, name, bound)?;
        bind().inspect_err(|_| {
            if at != *from {
                // Best effort: the failure the person sees is the binding's.
                let _ = self.move_to(id, at.clone(), from.clone(), bound);
            }
        })
    }
}

#[cfg(test)]
#[path = "machine_projects_tests.rs"]
mod tests;
