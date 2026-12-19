//! What one Linux run's cage holds ([`crate::bwrap::BwrapPlan`]), gathered from
//! the request, the configuration and the checked project copy ([ADR 0037]).
//!
//! Tool and library folders are bound read-only where they are, never copied,
//! under neutral names (`/opt/tools/<n>`): a folder naming the person's home,
//! its secrets, the app's data, the system's live state (`/proc`, `/run`, …) or
//! the runs' scratch folder is refused. A program outside every enabled folder
//! brings its own folder (checked the same way). The person's Rust toolchain is
//! given as on macOS ([`crate::cargo_home`]): the build's own cargo and rustup
//! homes in its fresh home, linking only to the proxies and toolchains, which
//! are bound like any tool.
//!
//! [ADR 0037]: ../../docs/adr/0037-computer-tools.md

use std::cell::RefCell;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use crate::bwrap::{
    Bind, BwrapPlan, CAGE_HOME, CAGE_TMP, CAGE_TOOLS, CAGE_WORK, CageHelper, SHARED_ETC, SYSTEM_DIRS,
    SYSTEM_PATH, system_layout,
};
use crate::cargo_home::{find_lock, stage, stage_rustup};
use crate::error::HostBuildError;
use crate::linux_runner::LocalSandboxedLinuxConfig;
use crate::port::BuildRequest;
use crate::runner::canonicalize_if_exists;
use crate::runner_env::neutral_env;
use crate::runner_place::Place;
use crate::runner_run::Checked;
use crate::seatbelt::{ensure_not_sensitive, validate_sbpl_path};
use crate::seatbelt_paths::{SENSITIVE_HOME_SUBPATHS, SYSTEM_DENIED_SUBPATHS};
use crate::snapshot_copy::create_private_dir;
use crate::tools::Program;

/// Secrets of a Linux home besides those of [`SENSITIVE_HOME_SUBPATHS`].
const LINUX_SENSITIVE_HOME: &[&str] = &[
    ".local/share/keyrings",
    ".password-store",
    ".pki",
    ".mozilla",
    ".thunderbird",
];
/// The system's live state and private places: never a tool folder (a socket
/// there would reach a service of the computer past the network namespace).
const FORBIDDEN_ROOTS: &[&str] = &[
    "/proc",
    "/sys",
    "/dev",
    "/run",
    "/var/run",
    "/tmp",
    "/var/tmp",
    "/etc",
    "/private/etc",
    "/private/tmp",
    "/private/var/tmp",
    "/private/var/run",
    "/private/var/db",
    "/boot",
    "/root",
];
/// Our own `/etc` files: a neutral user (`CAGE_ID`, at `CAGE_HOME`), local names only.
pub(crate) const ETC_FILES: &[(&str, &str)] = &[
    (
        "passwd",
        "root:x:0:0:root:/root:/bin/sh\nuser:x:1000:1000:user:/home/user:/bin/sh\n\
         nobody:x:65534:65534:nobody:/nonexistent:/usr/sbin/nologin\n",
    ),
    ("group", "root:x:0:\nuser:x:1000:\nnogroup:x:65534:\n"),
    ("hosts", "127.0.0.1\tlocalhost\n::1\tlocalhost\n"),
    (
        "nsswitch.conf",
        "passwd: files\ngroup: files\nshadow: files\nhosts: files\n",
    ),
];

/// Folders and files of the computer bound under [`CAGE_TOOLS`], each once.
#[derive(Debug, Default)]
pub(crate) struct ToolBinds {
    binds: Vec<Bind>,
}

impl ToolBinds {
    /// Where the run sees `host`: itself inside the system's folders (already
    /// there), inside a bound folder its place there, else a new bind.
    pub(crate) fn bind(&mut self, host: &Path) -> PathBuf {
        if let Some(seen) = self.seen(host) {
            return seen;
        }
        let slot = Path::new(CAGE_TOOLS).join(self.binds.len().to_string());
        let cage = if host.is_dir() {
            slot
        } else {
            slot.join(host.file_name().unwrap_or_else(|| "f".as_ref()))
        };
        self.binds.push(Bind {
            host: host.to_path_buf(),
            cage: cage.clone(),
        });
        cage
    }

    /// Binds `host` at an explicit neutral `cage` path (used for followed
    /// clones whose rewritten symlinks target that exact cage path).
    pub(crate) fn bind_at(&mut self, host: PathBuf, cage: PathBuf) {
        if !self.binds.iter().any(|b| b.cage == cage) {
            self.binds.push(Bind { host, cage });
        }
    }

    /// Where the run sees `host` without a new bind, if it does.
    pub(crate) fn seen(&self, host: &Path) -> Option<PathBuf> {
        if is_system(host) {
            return Some(host.to_path_buf());
        }
        self.binds.iter().find_map(|b| {
            let rel = host.strip_prefix(&b.host).ok()?;
            Some(if rel.as_os_str().is_empty() {
                b.cage.clone()
            } else {
                b.cage.join(rel)
            })
        })
    }

    pub(crate) fn into_binds(self) -> Vec<Bind> {
        self.binds
    }
}

/// Inside the system's folders, which every cage holds.
fn is_system(path: &Path) -> bool {
    SYSTEM_DIRS.iter().any(|dir| path.starts_with(dir))
}

/// Refuses `root` (canonical) as a tool folder when it is, holds or lies in the
/// person's home, a secret of it, the app's data, the runs' scratch folder or
/// the system's live state.
pub fn check_tool_root(
    root: &Path,
    home: &Path,
    anclav_home: Option<&Path>,
    scratch_root: &Path,
) -> Result<(), HostBuildError> {
    let root = validate_sbpl_path(root, false)?;
    let home = validate_sbpl_path(home, false)?;
    let mut denies: Vec<String> = SENSITIVE_HOME_SUBPATHS
        .iter()
        .chain(LINUX_SENSITIVE_HOME)
        .map(|rel| format!("{home}/{rel}"))
        .chain(FORBIDDEN_ROOTS.iter().map(|p| (*p).to_owned()))
        .chain(SYSTEM_DENIED_SUBPATHS.iter().map(|p| (*p).to_owned()))
        .collect();
    for own in anclav_home.into_iter().chain([scratch_root]) {
        denies.push(validate_sbpl_path(&canonicalize_if_exists(own), false)?);
    }
    ensure_not_sensitive(&root, &home, &denies)
}

pub(crate) fn check_root(
    root: &Path,
    home: &Path,
    anclav_home: Option<&Path>,
    scratch_root: &Path,
) -> Result<(), HostBuildError> {
    check_tool_root(root, home, anclav_home, scratch_root)
}

/// The cage of one run of `program` over `checked`; `helper` when the run is
/// to be restricted with Landlock too. Any tool root living under `host_home`
/// is staged through `place` so symlinks into the home are rewritten or dropped
/// before bind-mounting into `/opt/tools`.
pub(crate) fn plan(
    cfg: &LocalSandboxedLinuxConfig,
    request: &BuildRequest,
    checked: &Checked,
    program: &Program,
    helper: Option<&CageHelper>,
    place: &mut Place,
) -> Result<BwrapPlan, HostBuildError> {
    let home = canonicalize_if_exists(&cfg.host_home);
    let check = |root: &Path| check_root(root, &home, cfg.anclav_home.as_deref(), &cfg.scratch_root);
    let mut binds = ToolBinds::default();
    let mut path: Vec<PathBuf> = Vec::new();
    let roots = request.read_roots.iter().chain(&cfg.extra_readonly_roots);
    for (root, is_tool_dir) in roots
        .map(|r| (r, false))
        .chain(cfg.tool_dirs.iter().map(|d| (d, true)))
    {
        let Ok(real) = fs::canonicalize(root) else {
            check(root)?;
            continue;
        };
        check(&real)?;
        let staged = place.view_for_cage(&real, &home, Path::new(CAGE_TOOLS))?;
        let cage = binds.bind(&staged);
        if is_tool_dir {
            path.push(cage);
        } else if staged.join("bin").is_dir() {
            path.push(cage.join("bin"));
        }
    }

    let snapshot = &checked.snapshot;
    let mut env: Vec<(String, OsString)> = neutral_env(Path::new(CAGE_HOME), Path::new(CAGE_TMP))
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect();
    let cage_home = Path::new(CAGE_HOME);
    let program_cage = if program.rust_toolchain {
        let staged = stage_rust(cfg, checked, binds, place, &home)?;
        binds = staged.binds;
        if staged.rustup {
            env.push(("RUSTUP_HOME".into(), cage_home.join(".rustup").into()));
        }
        path.insert(0, cage_home.join(".cargo/bin"));
        cage_home
            .join(".cargo/bin")
            .join(program.path.file_name().unwrap_or(program.name.as_ref()))
    } else {
        let real = fs::canonicalize(&program.path).map_err(|e| HostBuildError::io("find the program", e))?;
        let mapped = place.within(&real).unwrap_or_else(|| real.clone());
        let cage = if let Some(cage) = binds.seen(&mapped) {
            cage
        } else {
            let dir = real.parent().unwrap_or(&real);
            check(dir)?;
            let staged_dir = place.view_for_cage(dir, &home, Path::new(CAGE_TOOLS))?;
            binds.bind(&staged_dir).join(real.file_name().unwrap_or_default())
        };
        if let Some(dir) = cage.parent() {
            path.insert(0, dir.to_path_buf());
        }
        cage
    };
    for (host_clone, cage_mount) in place.followed_cage_binds() {
        binds.bind_at(host_clone, cage_mount);
    }
    let mut search: Vec<String> = path.iter().map(|p| p.display().to_string()).collect();
    search.push(SYSTEM_PATH.to_owned());
    env.push(("PATH".into(), search.join(":").into()));
    env.push(("CARGO_HOME".into(), cage_home.join(".cargo").into()));

    let project = Path::new(CAGE_WORK).join(&request.project_name);
    let rel = checked
        .effective_cwd
        .strip_prefix(snapshot.snapshot_dir())
        .unwrap_or_else(|_| Path::new(""));
    Ok(BwrapPlan {
        system: system_layout(),
        etc: etc_binds(snapshot.work_root())?,
        project: Bind {
            host: snapshot.snapshot_dir().to_path_buf(),
            cage: project.clone(),
        },
        home: snapshot.scratch_home().to_path_buf(),
        tmp: snapshot.scratch_tmp().to_path_buf(),
        read_only: binds.into_binds(),
        helper: helper.cloned(),
        env,
        cwd: if rel.as_os_str().is_empty() {
            project
        } else {
            project.join(rel)
        },
        program: program_cage,
        args: request.args.clone(),
    })
}

/// What [`stage_rust`] made.
struct StagedRust {
    binds: ToolBinds,
    rustup: bool,
}

/// The build's own cargo home (and rustup home) in its fresh home, linking to
/// the person's proxies and toolchains as the cage sees them (neutralized via
/// `place` when living inside `home`).
fn stage_rust(
    cfg: &LocalSandboxedLinuxConfig,
    checked: &Checked,
    binds: ToolBinds,
    place: &mut Place,
    home: &Path,
) -> Result<StagedRust, HostBuildError> {
    let snapshot = &checked.snapshot;
    let cell = RefCell::new((binds, place, None::<HostBuildError>));
    let seen = |real: &Path| {
        let mut state = cell.borrow_mut();
        let staged = match state.1.view_for_cage(real, home, Path::new(CAGE_TOOLS)) {
            Ok(s) => s,
            Err(e) => {
                if state.2.is_none() {
                    state.2 = Some(e);
                }
                real.to_path_buf()
            }
        };
        state.0.bind(&staged)
    };
    if let Some(ref real) = cfg.cargo_home_readonly {
        let lock = find_lock(snapshot.snapshot_dir(), &checked.effective_cwd);
        let own = snapshot.scratch_home().join(".cargo");
        stage(&canonicalize_if_exists(real), &own, &lock, &seen)?;
    }
    let rustup = cfg.rustup_home_readonly.as_ref().map(|real| {
        let own = snapshot.scratch_home().join(".rustup");
        stage_rustup(&canonicalize_if_exists(real), &own, &seen)
    });
    let rustup = rustup.transpose()?.is_some();
    let (binds, _, err) = cell.into_inner();
    if let Some(err) = err {
        return Err(err);
    }
    Ok(StagedRust { binds, rustup })
}

/// The computer's shared `/etc` entries that exist, and ours, written into the
/// run's work folder (outside what the run sees).
fn etc_binds(work_root: &Path) -> Result<Vec<Bind>, HostBuildError> {
    let mut binds: Vec<Bind> = SHARED_ETC
        .iter()
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .map(|p| Bind {
            host: p.clone(),
            cage: p,
        })
        .collect();
    let own = work_root.join("etc");
    create_private_dir(&own, "make the cage's own /etc files")?;
    for (name, text) in ETC_FILES {
        let file = own.join(name);
        fs::write(&file, text).map_err(|e| HostBuildError::io("write the cage's own /etc files", e))?;
        binds.push(Bind {
            host: file,
            cage: Path::new("/etc").join(name),
        });
    }
    Ok(binds)
}

#[cfg(test)]
#[path = "linux_plan_tests.rs"]
mod tests;
