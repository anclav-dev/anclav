//! The host's own programs (`ssh`, `ssh-agent`, `ssh-add`, `ssh-keyscan`,
//! `secret-tool`, the password managers' command lines, `git`) the one safe way:
//! found in absolute folders only and run with a fixed `PATH` and a cleared
//! environment, so a folder of the moment (`.`, a project's
//! `node_modules/.bin`) on the caller's `PATH` never stands in for one of them
//! or for what it runs (Homebrew's `bw` is a script that runs `node`). What
//! anclav starts for the person instead (a terminal, the file manager) keeps
//! the person's environment, without what the app's own package set for
//! itself ([`for_the_person`]).

mod person;
mod run;

pub use person::{APPIMAGE_VARS, for_the_person};
pub use run::{
    RunError, RunLimits, RunOutput, RunOutputZeroizing, kill_process_group, run_bounded,
    run_bounded_with_stdin, run_bounded_zeroizing, run_bounded_zeroizing_with_stdin,
};

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Where Homebrew and the managers' own installers put the programs: an app
/// started from the Finder has a short `PATH`.
const USUAL_DIRS: [&str; 2] = ["/opt/homebrew/bin", "/usr/local/bin"];
/// The system's own programs, always on the child's `PATH`.
const SYSTEM_DIRS: [&str; 2] = ["/usr/bin", "/bin"];
/// Where the host's own tools are when `PATH` (an app started from the Finder,
/// a cron job, the VMM's cleared environment) does not name the folder.
const HOST_DIRS: [&str; 4] = ["/usr/bin", "/bin", "/usr/sbin", "/sbin"];

/// The folders a program is looked for in, in order: absolute ones only.
#[derive(Debug, Clone)]
pub struct ProgramDirs(Vec<PathBuf>);

impl ProgramDirs {
    /// The absolute folders of `PATH`, then the usual install folders.
    pub fn from_env() -> Self {
        Self::from_path(&std::env::var_os("PATH").unwrap_or_default())
    }

    /// The absolute folders of a `PATH` value, then the usual install folders.
    pub fn from_path(path: &OsStr) -> Self {
        let mut dirs: Vec<PathBuf> = std::env::split_paths(path).filter(|d| d.is_absolute()).collect();
        dirs.extend(USUAL_DIRS.iter().map(PathBuf::from));
        Self(dirs)
    }

    /// Only these folders (tests, with fake programs).
    pub fn only(dirs: Vec<PathBuf>) -> Self {
        Self(dirs.into_iter().filter(|d| d.is_absolute()).collect())
    }

    /// These folders, then the system's own (`/usr/bin`, `/bin`, `/usr/sbin`, `/sbin`).
    #[must_use]
    pub fn with_host_dirs(mut self) -> Self {
        self.0.extend(HOST_DIRS.iter().map(PathBuf::from));
        self
    }

    /// Where the host's own programs are installed, never the inherited `PATH`
    /// (a shell's may name a synced project's folder, where a guest could have
    /// put a program of its own): on macOS Homebrew's, `/usr/local`'s and the
    /// active developer tools' (not `/usr/bin`, whose developer-tool stand-ins
    /// may ask to install the Xcode tools: the one they run is found directly);
    /// elsewhere the system's and `/usr/local`'s.
    pub fn fixed() -> Self {
        if cfg!(target_os = "macos") {
            let developer = std::fs::read_link("/var/db/xcode_select_link")
                .unwrap_or_else(|_| PathBuf::from("/Library/Developer/CommandLineTools"));
            Self::only(vec![
                PathBuf::from("/opt/homebrew/bin"),
                PathBuf::from("/usr/local/bin"),
                developer.join("usr/bin"),
            ])
        } else {
            Self::only(["/usr/bin", "/usr/local/bin", "/bin"].map(PathBuf::from).into())
        }
    }

    /// The folders, in the order they are looked in.
    pub fn dirs(&self) -> &[PathBuf] {
        &self.0
    }

    /// The first executable file named `name` in these folders.
    pub fn find(&self, name: &str) -> Option<PathBuf> {
        self.0.iter().map(|d| d.join(name)).find(|p| is_program(p))
    }

    /// Every executable file named `name` in these folders, by its real path
    /// (a link to one already found is the same program), at most `max`.
    pub fn find_all(&self, name: &str, max: usize) -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = Vec::new();
        for program in self.0.iter().map(|d| d.join(name)).filter(|p| is_program(p)) {
            let real = program.canonicalize().unwrap_or(program);
            if !found.contains(&real) && found.len() < max {
                found.push(real);
            }
        }
        found
    }
}

/// One of the host's own programs, by name, from absolute folders only.
pub fn host_program(name: &str) -> Option<PathBuf> {
    ProgramDirs::from_env().with_host_dirs().find(name)
}

/// [`host_program`] as a command: run with a fixed `PATH` and the environment
/// cleared down to the variables named in `keep`.
pub fn host_command(name: &str, keep: &[&str]) -> Option<Command> {
    host_program(name).map(|path| command_at(&path, keep))
}

/// The program at `path` (absolute) with a fixed `PATH` and the environment
/// cleared down to the variables named in `keep`.
pub fn command_at(path: &Path, keep: &[&str]) -> Command {
    let mut command = Command::new(path);
    command.env_clear().env("PATH", child_path(path));
    for var in keep {
        if let Some(value) = std::env::var_os(var) {
            command.env(var, value);
        }
    }
    command
}

fn is_program(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// The child's `PATH`: the program's own folder, the system's, Homebrew's.
pub fn child_path(program: &Path) -> OsString {
    let mut dirs: Vec<PathBuf> = program.parent().map(Path::to_path_buf).into_iter().collect();
    dirs.extend(SYSTEM_DIRS.iter().chain(&USUAL_DIRS).map(PathBuf::from));
    dirs.dedup();
    std::env::join_paths(dirs).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn programs_come_from_absolute_folders_only_and_run_with_a_fixed_path() {
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("ssh-add");
        std::fs::write(&fake, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        // A relative entry naming a folder with the program in it is skipped.
        let relative = dir.path().strip_prefix("/").unwrap();
        let path = std::env::join_paths([relative.to_path_buf(), PathBuf::from(".")]).unwrap();
        let found = ProgramDirs::from_path(&path).with_host_dirs().find("ssh-add");
        assert!(
            found.as_deref().is_none_or(|p| p.is_absolute() && p != fake),
            "{found:?}"
        );
        // An absolute one is taken as named.
        let path = std::env::join_paths([dir.path()]).unwrap();
        assert_eq!(ProgramDirs::from_path(&path).find("ssh-add"), Some(fake.clone()));
        // A file that is not executable is not a program.
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(
            ProgramDirs::only(vec![dir.path().to_owned()]).find("ssh-add"),
            None
        );

        let cmd = command_at(&fake, &[]);
        let envs: Vec<_> = cmd.get_envs().collect();
        assert_eq!(envs.len(), 1, "only PATH: {envs:?}");
        let child = envs[0].1.unwrap();
        assert!(std::env::split_paths(child).all(|d| d.is_absolute()));
        assert_eq!(std::env::split_paths(child).next().as_deref(), Some(dir.path()));
    }
}
