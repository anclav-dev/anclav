//! The bubblewrap command line of one caged run on Linux ([ADR 0037]), built by
//! a pure function from a plan so what the cage holds is tested on every host.
//!
//! Every namespace is new (the network one too: no route out), the process
//! dies with the runner, has a session of its own, no capabilities, a neutral
//! host name, user and environment. The root is an empty tmpfs, read-only once
//! filled: the system's `/usr` (and the `/bin`, `/sbin`, `/lib*` links or
//! folders), the few `/etc` files programs need (the loader's cache, TLS
//! certificates, `alternatives`) and our own `passwd`, `group`, `hosts` and
//! `nsswitch.conf` naming only a neutral `user` (never the computer's). The
//! project copy is writable at `/work/<project>`, a fresh home at `/home/user`
//! and a fresh `/tmp`; the enabled tool and library folders are read-only at
//! `/opt/tools/<n>`, never at their real place. Nothing else of the computer
//! exists inside: not its home, the app's data, keys or sockets.
//!
//! [ADR 0037]: ../../docs/adr/0037-computer-tools.md

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use crate::cage_exec::helper_argv;
use crate::error::HostBuildError;
use crate::seatbelt::validate_sbpl_path;

/// Where the cage's own folders are.
pub(crate) const CAGE_HOME: &str = "/home/user";
pub(crate) const CAGE_TMP: &str = "/tmp";
pub(crate) const CAGE_WORK: &str = "/work";
pub(crate) const CAGE_TOOLS: &str = "/opt/tools";
/// Where the Landlock helper is, under a neutral name.
pub(crate) const CAGE_HELPER_DIR: &str = "/run/cage";
const CAGE_HELPER_NAME: &str = "exec";
const CAGE_HOSTNAME: &str = "localhost";
/// The neutral user's number inside (and its group's), as our `passwd` names it.
pub(crate) const CAGE_ID: &str = "1000";
/// The system's program and library folders, bound read-only (or linked as on the computer).
pub(crate) const SYSTEM_DIRS: &[&str] = &["/usr", "/bin", "/sbin", "/lib", "/lib32", "/lib64", "/libx32"];
/// The computer's `/etc` entries a program may need, bound read-only where they exist.
pub(crate) const SHARED_ETC: &[&str] = &[
    "/etc/ld.so.cache",
    "/etc/ssl",
    "/etc/pki",
    "/etc/ca-certificates",
    "/etc/alternatives",
];
/// Devices a program writes to (`> /dev/null`), and shared memory.
pub(crate) const DEV_WRITABLE: &[&str] = &["/dev/null", "/dev/zero", "/dev/full", "/dev/shm"];
/// The system part of a run's `PATH`.
pub(crate) const SYSTEM_PATH: &str = "/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin";

/// How one of [`SYSTEM_DIRS`] is on this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SystemEntry {
    Dir(PathBuf),
    Link { path: PathBuf, target: PathBuf },
}

/// A folder or file of the computer and where the run sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Bind {
    pub(crate) host: PathBuf,
    pub(crate) cage: PathBuf,
}

/// The program that restricts itself with Landlock and then becomes the run's
/// program (the VMM itself, started with [`crate::CAGE_EXEC_FLAG`]), and the
/// libraries it loads from beside itself: each a file and the name it is loaded by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CageHelper {
    pub exe: PathBuf,
    pub beside: Vec<(PathBuf, String)>,
}

/// Everything one run's cage holds.
#[derive(Debug, Clone)]
pub(crate) struct BwrapPlan {
    pub(crate) system: Vec<SystemEntry>,
    /// Read-only files of `/etc`: the computer's shared ones and ours.
    pub(crate) etc: Vec<Bind>,
    /// The project copy (writable).
    pub(crate) project: Bind,
    /// The run's fresh home and temporary folder (writable).
    pub(crate) home: PathBuf,
    pub(crate) tmp: PathBuf,
    /// Tool and library folders or files, under [`CAGE_TOOLS`].
    pub(crate) read_only: Vec<Bind>,
    /// `None`: no Landlock layer (the kernel has none).
    pub(crate) helper: Option<CageHelper>,
    pub(crate) env: Vec<(String, OsString)>,
    pub(crate) cwd: PathBuf,
    pub(crate) program: PathBuf,
    pub(crate) args: Vec<String>,
}

/// This computer's [`SYSTEM_DIRS`] as they are (absent ones left out).
pub(crate) fn system_layout() -> Vec<SystemEntry> {
    SYSTEM_DIRS
        .iter()
        .map(Path::new)
        .filter_map(|path| {
            let meta = fs::symlink_metadata(path).ok()?;
            if meta.file_type().is_symlink() {
                let target = fs::read_link(path).ok()?;
                Some(SystemEntry::Link {
                    path: path.to_path_buf(),
                    target,
                })
            } else {
                meta.is_dir().then(|| SystemEntry::Dir(path.to_path_buf()))
            }
        })
        .collect()
}

/// The bubblewrap arguments of `plan`; refused when any path is not a clean
/// absolute one or a tool is bound outside [`CAGE_TOOLS`].
pub(crate) fn bwrap_args(plan: &BwrapPlan) -> Result<Vec<OsString>, HostBuildError> {
    let mut a = isolation();
    a.extend(words(&["--uid", CAGE_ID, "--gid", CAGE_ID, "--clearenv"]));
    a.extend(system_args(&plan.system)?);
    for bind in &plan.etc {
        push_bind(&mut a, "--ro-bind", &bind.host, &bind.cage)?;
    }
    push_bind(&mut a, "--bind", &plan.home, Path::new(CAGE_HOME))?;
    push_bind(&mut a, "--bind", &plan.tmp, Path::new(CAGE_TMP))?;
    if !plan.project.cage.starts_with(CAGE_WORK) {
        return Err(misplaced(&plan.project.cage));
    }
    push_bind(&mut a, "--bind", &plan.project.host, &plan.project.cage)?;
    for bind in &plan.read_only {
        if !bind.cage.starts_with(CAGE_TOOLS) {
            return Err(misplaced(&bind.cage));
        }
        push_bind(&mut a, "--ro-bind", &bind.host, &bind.cage)?;
    }
    let helper_dir = Path::new(CAGE_HELPER_DIR);
    if let Some(ref helper) = plan.helper {
        push_bind(
            &mut a,
            "--ro-bind",
            &helper.exe,
            &helper_dir.join(CAGE_HELPER_NAME),
        )?;
        for (file, name) in &helper.beside {
            push_bind(
                &mut a,
                "--ro-bind",
                file,
                &helper_dir.join(plain_file_name(name)?),
            )?;
        }
    }
    // Filled: nothing more may be made at the root.
    a.extend(words(&["--remount-ro", "/"]));
    for (key, value) in &plan.env {
        if key.is_empty() || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return Err(HostBuildError::InvalidArgument {
                arg: key.clone(),
                reason: "an environment name of a caged run is not plain",
            });
        }
        a.extend([OsString::from("--setenv"), key.into(), value.clone()]);
    }
    a.extend([OsString::from("--chdir"), checked(&plan.cwd)?.into()]);
    if plan.helper.is_some() {
        a.push(helper_dir.join(CAGE_HELPER_NAME).into());
        let (read, write) = landlock_rules(plan);
        a.extend(helper_argv(&read, &write));
    }
    // An absolute program path: bubblewrap stops reading options at it, so the
    // program's own arguments are never taken for bubblewrap's.
    a.push(checked(&plan.program)?.into());
    a.extend(plan.args.iter().map(OsString::from));
    Ok(a)
}

/// The arguments of a probe that this computer's bubblewrap can make the
/// namespaces a run needs, ending in `program`.
pub(crate) fn probe_args(system: &[SystemEntry], program: &Path) -> Result<Vec<OsString>, HostBuildError> {
    let mut a = isolation();
    a.extend(system_args(system)?);
    a.push(checked(program)?.into());
    Ok(a)
}

/// What the helper lets the program read (and run), and write, inside the cage.
pub(crate) fn landlock_rules(plan: &BwrapPlan) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut read: Vec<PathBuf> = plan
        .system
        .iter()
        .filter_map(|entry| match entry {
            SystemEntry::Dir(path) => Some(path.clone()),
            SystemEntry::Link { .. } => None,
        })
        .collect();
    read.extend(["/etc", "/proc", "/dev"].map(PathBuf::from));
    if !plan.read_only.is_empty() {
        read.push(PathBuf::from(CAGE_TOOLS));
    }
    let mut write = vec![
        plan.project.cage.clone(),
        PathBuf::from(CAGE_HOME),
        PathBuf::from(CAGE_TMP),
    ];
    write.extend(DEV_WRITABLE.iter().map(PathBuf::from));
    (read, write)
}

/// New namespaces of every kind, the network's too; tied to the runner's life.
fn isolation() -> Vec<OsString> {
    words(&[
        "--unshare-all",
        "--die-with-parent",
        "--new-session",
        "--cap-drop",
        "ALL",
        "--hostname",
        CAGE_HOSTNAME,
    ])
}

fn system_args(system: &[SystemEntry]) -> Result<Vec<OsString>, HostBuildError> {
    let mut a = Vec::new();
    for entry in system {
        match entry {
            SystemEntry::Dir(path) => push_bind(&mut a, "--ro-bind", path, path)?,
            SystemEntry::Link { path, target } => {
                a.extend([OsString::from("--symlink"), target.into(), checked(path)?.into()]);
            }
        }
    }
    a.extend(words(&["--proc", "/proc", "--dev", "/dev"]));
    Ok(a)
}

fn push_bind(a: &mut Vec<OsString>, how: &str, host: &Path, cage: &Path) -> Result<(), HostBuildError> {
    a.extend([how.into(), checked(host)?.into(), checked(cage)?.into()]);
    Ok(())
}

/// `path` when it is clean and absolute (no `.`/`..`, no control characters, not `/`).
fn checked(path: &Path) -> Result<String, HostBuildError> {
    validate_sbpl_path(path, false)
}

fn plain_file_name(name: &str) -> Result<&str, HostBuildError> {
    let plain = !name.is_empty()
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'+'));
    if plain {
        Ok(name)
    } else {
        Err(HostBuildError::InvalidArgument {
            arg: name.to_owned(),
            reason: "a library beside the cage's helper has no plain name",
        })
    }
}

fn misplaced(cage: &Path) -> HostBuildError {
    HostBuildError::InvalidSandboxPath {
        path: cage.to_path_buf(),
        reason: "a caged run's folder is bound outside its place",
    }
}

fn words(list: &[&str]) -> Vec<OsString> {
    list.iter().map(OsString::from).collect()
}

#[cfg(test)]
#[path = "bwrap_tests.rs"]
mod tests;
