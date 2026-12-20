//! Project files held for review (ADR 0006): the machine changed a file that
//! tools on this computer run by themselves (`.mcp.json`, git hooks, editor
//! tasks). The person sees how the machine's version differs from the file here
//! and accepts exactly that version. One use case for the command line and the
//! app.

use std::path::{Component, Path, PathBuf};

use anclav_domain::{Profile, ProfileId, ProjectError};

use crate::error::{AppError, StepExt};
use crate::ports::{MachineRuntime, ProfileStore, TextDiff};

/// The machine's version of a file waiting for review.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileReview {
    /// The version shown: what accepting applies, and only it.
    pub hash: String,
    pub size: u64,
    /// The unified diff of the file here against the machine's version; none
    /// when that version is not text, or too long to show.
    pub diff: Option<String>,
}

#[derive(Debug)]
pub struct ReviewService<'a, S, R, D> {
    pub store: &'a S,
    pub runtime: &'a R,
    pub diff: &'a D,
}

impl<S: ProfileStore, R: MachineRuntime, D: TextDiff> ReviewService<'_, S, R, D> {
    /// The machine's present version of `path` in `project`; the machine must
    /// be running.
    pub fn look(&self, id: &ProfileId, project: &str, path: &str) -> Result<FileReview, AppError> {
        let here = self.host_file(id, project, path)?;
        let version = self
            .runtime
            .guest_version(id, project, path)
            .step("read the machine's version")?;
        let diff = version
            .text
            .as_deref()
            .map(|text| self.diff.unified(&here, path, text))
            .transpose()
            .step("compare the versions")?;
        Ok(FileReview {
            hash: version.hash,
            size: version.size,
            diff,
        })
    }

    /// Applies the machine's version of the file if it is still the one with
    /// `hash` (a version changed since is refused); the next sync brings it here.
    pub fn accept(&self, id: &ProfileId, project: &str, path: &str, hash: &str) -> Result<(), AppError> {
        self.host_file(id, project, path)?;
        self.runtime
            .accept_file(id, project, path, hash)
            .step("accept the file")
    }

    /// Where the file is on this computer: a path inside the project's folder.
    fn host_file(&self, id: &ProfileId, project: &str, path: &str) -> Result<PathBuf, AppError> {
        let profile: Profile = self
            .store
            .load(id)
            .step("load profile")?
            .ok_or_else(|| AppError::NotFound(id.clone()))?;
        let found = profile
            .projects
            .iter()
            .find(|p| p.name.as_str() == project)
            .ok_or_else(|| ProjectError::NotFound(project.to_owned()))?;
        let rel = inside(path)?;
        let mut cur = found.host_path.clone();
        let mut parts = rel.components().peekable();
        while let Some(part) = parts.next() {
            cur.push(part);
            let is_last = parts.peek().is_none();
            match cur.symlink_metadata() {
                Ok(m) if m.file_type().is_symlink() => {
                    return Err(ProjectError::NotInProject(path.to_owned()).into());
                }
                Ok(m) if !is_last && !m.file_type().is_dir() => {
                    return Err(ProjectError::NotInProject(path.to_owned()).into());
                }
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
                Err(_) => return Err(ProjectError::NotInProject(path.to_owned()).into()),
            }
        }
        Ok(found.host_path.join(rel))
    }
}

/// A path inside a project: names only, no `..`, not absolute.
fn inside(path: &str) -> Result<&Path, ProjectError> {
    let p = Path::new(path);
    let names = p.components().all(|c| matches!(c, Component::Normal(_)));
    if names && !path.is_empty() {
        Ok(p)
    } else {
        Err(ProjectError::NotInProject(path.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::{FakeHost, FakeRuntime, FakeStore, FakeVault};
    use crate::ports::PortResult;
    use crate::profiles::{ProfileService, ProjectOptions};
    use rand::SeedableRng;
    use rand::rngs::StdRng;
    use std::cell::RefCell;

    /// Says what it was asked to compare.
    #[derive(Default)]
    struct SeenDiff(RefCell<Vec<(PathBuf, String)>>);

    impl TextDiff for SeenDiff {
        fn unified(&self, here: &Path, path: &str, text: &str) -> PortResult<String> {
            self.0.borrow_mut().push((here.to_owned(), text.to_owned()));
            Ok(format!("+{path}\n"))
        }
    }

    #[test]
    fn only_paths_inside_the_project_are_looked_at() {
        assert!(inside(".mcp.json").is_ok());
        assert!(inside(".git/hooks/pre-commit").is_ok());
        for bad in ["", "../x", "/etc/passwd", "a/../../b"] {
            assert!(inside(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_review_compares_the_file_in_the_projects_folder_and_nothing_outside_it() {
        let (store, runtime, diff) = (FakeStore::default(), FakeRuntime::default(), SeenDiff::default());
        let vault = FakeVault::default();
        let profiles = ProfileService::new(&store, &FakeHost, &vault);
        let mut rng = StdRng::seed_from_u64(1);
        let p = profiles.create("Work", &mut rng).unwrap();
        let guard = anclav_domain::FolderGuard {
            home: "/Users/me".into(),
            data_dir: "/Users/me/Library/Application Support/Anclav".into(),
            personal: Vec::new(),
            extra_forbidden: Vec::new(),
        };
        let options = ProjectOptions {
            name: Some("app"),
            ignore: vec![],
            allow_private_keys: false,
            keep_git_identity: false,
            guard: &guard,
        };
        profiles
            .add_project(&p.id, "/Users/me/app".into(), options, &mut rng)
            .unwrap();
        let review = ReviewService {
            store: &store,
            runtime: &runtime,
            diff: &diff,
        };
        assert!(matches!(
            review.look(&p.id, "app", "../../.ssh/id_ed25519"),
            Err(AppError::Project(ProjectError::NotInProject(_)))
        ));
        assert!(matches!(
            review.accept(&p.id, "other", ".mcp.json", "00"),
            Err(AppError::Project(ProjectError::NotFound(_)))
        ));
        assert!(diff.0.borrow().is_empty(), "nothing compared");
    }

    #[test]
    fn a_review_refuses_symlinks_on_the_host_path() {
        struct TempDir(PathBuf);
        impl Drop for TempDir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let base = std::env::temp_dir().join(format!("anclav-review-symlink-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let tmp = TempDir(base);
        let home = tmp.0.join("home");
        let project_dir = home.join("app");
        let outside = tmp.0.join("outside");
        std::fs::create_dir_all(&project_dir).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret"), "top-secret").unwrap();
        std::os::unix::fs::symlink(&outside, project_dir.join(".claude")).unwrap();
        std::os::unix::fs::symlink(outside.join("secret"), project_dir.join(".mcp.json")).unwrap();

        let (store, runtime, diff) = (FakeStore::default(), FakeRuntime::default(), SeenDiff::default());
        let vault = FakeVault::default();
        let profiles = ProfileService::new(&store, &FakeHost, &vault);
        let mut rng = StdRng::seed_from_u64(2);
        let p = profiles.create("Work", &mut rng).unwrap();
        let guard = anclav_domain::FolderGuard {
            home: home.clone(),
            data_dir: home.join("Library/Application Support/Anclav"),
            personal: Vec::new(),
            extra_forbidden: Vec::new(),
        };
        let options = ProjectOptions {
            name: Some("app"),
            ignore: vec![],
            allow_private_keys: false,
            keep_git_identity: false,
            guard: &guard,
        };
        profiles
            .add_project(&p.id, project_dir, options, &mut rng)
            .unwrap();
        let review = ReviewService {
            store: &store,
            runtime: &runtime,
            diff: &diff,
        };
        for bad in [".claude/secret", ".mcp.json"] {
            assert!(
                matches!(
                    review.look(&p.id, "app", bad),
                    Err(AppError::Project(ProjectError::NotInProject(_)))
                ),
                "{bad} must be refused"
            );
        }
        assert!(diff.0.borrow().is_empty(), "nothing compared");
    }
}
