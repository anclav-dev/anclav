//! The environment of a sandboxed build ([ADR 0030]): cleared, then the runner's
//! fixed set, the same for every program.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::HostBuildError;
use crate::port::BuildRequest;
use crate::runner::{LocalSandboxedMacConfig, canonicalize_if_exists, collect_readonly_roots};
use crate::runner_place::Place;
use crate::runner_proc::ToolchainLinks;
use crate::seatbelt::{ensure_not_sensitive, sensitive_denies, validate_sbpl_path};
use crate::seatbelt_paths::SYSTEM_EXEC_SUBPATHS;
use crate::snapshot::ProjectSnapshot;
use crate::tools::Program;

/// The macOS SDK in Xcode and in the Command Line Tools, relative to the developer directory.
const MACOS_SDK_IN_XCODE: &str = "Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk";
const MACOS_SDK_IN_CLT: &str = "SDKs/MacOSX.sdk";
/// Cargo encoded `RUSTFLAGS` delimiter (ASCII Unit Separator).
const CARGO_ENCODED_SEP: char = '\x1f';

/// What a developer directory's tools read: the whole application when it is
/// inside one (Xcode's tools load its frameworks and plug-ins), else the directory.
pub(crate) fn developer_root(dev: &Path) -> PathBuf {
    dev.ancestors()
        .find(|dir| dir.extension().is_some_and(|ext| ext == "app"))
        .unwrap_or(dev)
        .to_path_buf()
}

/// The developer directory's macOS SDK: naming it spares the tools reading which
/// system this Mac runs (its version files are unreadable in the sandbox).
pub(crate) fn macos_sdk(dev: &Path) -> Option<PathBuf> {
    [MACOS_SDK_IN_XCODE, MACOS_SDK_IN_CLT]
        .iter()
        .map(|rel| dev.join(rel))
        .find_map(|sdk| fs::canonicalize(sdk).ok())
}

/// Keeps the folders of `path` a build may start programs from (the sandbox's
/// [`crate::seatbelt`] rules): others would only fail, or name what is not reachable.
pub(crate) fn runnable_path(path: &str, roots: &[PathBuf], own: &[&Path]) -> String {
    path.split(':')
        .filter(|entry| {
            let entry = Path::new(entry);
            entry.is_absolute()
                && (SYSTEM_EXEC_SUBPATHS.iter().any(|root| entry.starts_with(root))
                    || roots.iter().any(|root| entry.starts_with(root))
                    || own.iter().any(|root| entry.starts_with(root)))
        })
        .collect::<Vec<_>>()
        .join(":")
}

/// The environment every caged run gets, whatever the cage: its own home and
/// temporary folder, a neutral user, neither the computer's locale nor its time
/// zone (what the guest's code prints names neither), and package managers
/// offline. Any program may start cargo (a build phase, a script): offline too.
pub(crate) fn neutral_env(home: &Path, tmp: &Path) -> Vec<(&'static str, OsString)> {
    vec![
        ("HOME", home.into()),
        ("TMPDIR", tmp.into()),
        ("USER", "user".into()),
        ("LOGNAME", "user".into()),
        ("LANG", "C.UTF-8".into()),
        ("LC_ALL", "C.UTF-8".into()),
        ("TZ", "UTC".into()),
        ("NPM_CONFIG_OFFLINE", "true".into()),
        ("NPM_CONFIG_CACHE", home.join(".npm").into()),
        ("CARGO_NET_OFFLINE", "true".into()),
    ]
}

pub(crate) fn apply_scrubbed_env(
    cmd: &mut Command,
    cfg: &LocalSandboxedMacConfig,
    snapshot: &ProjectSnapshot,
    project_name: &str,
    toolchain: &ToolchainLinks,
) {
    cmd.env_clear();
    let scrubbed = toolchain.scrub_path(&cfg.tool_search_path, cfg.cargo_home_readonly.as_deref());
    let roots = collect_readonly_roots(cfg, toolchain);
    cmd.env("PATH", runnable_path(&scrubbed, &roots, &[snapshot.work_root()]));
    cmd.envs(neutral_env(snapshot.scratch_home(), snapshot.scratch_tmp()));
    let mut remaps = vec![
        format!(
            "--remap-path-prefix={}=/work/{project_name}",
            snapshot.snapshot_dir().display()
        ),
        format!(
            "--remap-path-prefix={}=/home/user",
            snapshot.scratch_home().display()
        ),
    ];
    if let Some(ref cargo_link) = toolchain.cargo_home {
        remaps.push(format!(
            "--remap-path-prefix={}=/home/user/.cargo",
            cargo_link.display()
        ));
        cmd.env("CARGO_HOME", cargo_link);
    } else {
        cmd.env("CARGO_HOME", snapshot.scratch_home().join(".cargo"));
    }
    if let Some(ref rustup_link) = toolchain.rustup_home {
        remaps.push(format!(
            "--remap-path-prefix={}=/home/user/.rustup",
            rustup_link.display()
        ));
        cmd.env("RUSTUP_HOME", rustup_link);
    }
    cmd.env(
        "CARGO_ENCODED_RUSTFLAGS",
        remaps.join(&CARGO_ENCODED_SEP.to_string()),
    );

    if let Some(ref dev_dir) = cfg.developer_dir {
        let dev_dir = canonicalize_if_exists(dev_dir);
        if let Some(sdk) = macos_sdk(&dev_dir) {
            cmd.env("SDKROOT", sdk);
        }
        cmd.env("DEVELOPER_DIR", dev_dir);
    }
}

/// Validates per-request `read_roots` and `program_path` against Seatbelt's
/// sensitive-path rules before anything in the home is cloned into the place.
pub(crate) fn validated_mac_request_roots(
    cfg: &LocalSandboxedMacConfig,
    request: &BuildRequest,
    initial: &Program,
) -> Result<Vec<PathBuf>, HostBuildError> {
    if request.program_path.is_none() && request.read_roots.is_empty() {
        return Ok(Vec::new());
    }
    let canonical_home = canonicalize_if_exists(&cfg.host_home);
    let real_home = validate_sbpl_path(&canonical_home, false)?;
    let anclav_home = cfg
        .anclav_home
        .as_deref()
        .map(|p| validate_sbpl_path(&canonicalize_if_exists(p), false))
        .transpose()?;
    let denies = sensitive_denies(&real_home, anclav_home.as_deref());
    let check = |p: &Path| -> Result<(), HostBuildError> {
        let s = validate_sbpl_path(p, false)?;
        ensure_not_sensitive(&s, &real_home, &denies)
    };

    let mut roots = Vec::new();
    for root in &request.read_roots {
        if let Ok(real) = fs::canonicalize(root) {
            check(&real)?;
            roots.push(real);
        } else {
            check(root)?;
        }
    }
    if request.program_path.is_some() {
        check(&initial.path)?;
        let real_prog =
            fs::canonicalize(&initial.path).map_err(|e| HostBuildError::io("find the program", e))?;
        check(&real_prog)?;
        if !initial.rust_toolchain && !program_already_covered(cfg, &roots, &real_prog) {
            let dir = real_prog.parent().unwrap_or(&real_prog);
            check(dir)?;
            roots.push(dir.to_path_buf());
        }
    }
    Ok(roots)
}

fn program_already_covered(cfg: &LocalSandboxedMacConfig, roots: &[PathBuf], real_prog: &Path) -> bool {
    SYSTEM_EXEC_SUBPATHS.iter().any(|sys| real_prog.starts_with(sys))
        || cfg
            .developer_dir
            .as_deref()
            .is_some_and(|d| real_prog.starts_with(developer_root(&canonicalize_if_exists(d))))
        || cfg
            .tool_dirs
            .iter()
            .chain(&cfg.extra_readonly_roots)
            .any(|d| real_prog.starts_with(canonicalize_if_exists(d)))
        || roots.iter().any(|r| real_prog.starts_with(r))
}

/// Resolves an explicit program path into its neutral clone inside `place` when
/// its parent or canonical path lives under the person's home.
pub(crate) fn map_program_in_place(place: &Place, raw: &Path) -> PathBuf {
    if let (Some(parent), Some(name)) = (raw.parent(), raw.file_name())
        && let Some(cloned_dir) = place.within(&canonicalize_if_exists(parent))
    {
        let candidate = cloned_dir.join(name);
        if candidate.exists() {
            return candidate;
        }
    }
    let real = canonicalize_if_exists(raw);
    place.within(&real).unwrap_or(real)
}

/// Prepends neutral tool bin directories from `extra_roots` (and the program's
/// directory when explicitly specified) to `cfg.tool_search_path`.
pub(crate) fn prepend_extra_tool_paths(
    cfg: &mut LocalSandboxedMacConfig,
    place: &Place,
    request: &BuildRequest,
    program: &Program,
    extra_roots: &[PathBuf],
) {
    let mut extra_path = Vec::new();
    if request.program_path.is_some()
        && !program.rust_toolchain
        && let Some(dir) = program.path.parent()
    {
        extra_path.push(dir.display().to_string());
    }
    for root in extra_roots {
        let mapped = place.within(root).unwrap_or_else(|| root.clone());
        let bin = mapped.join("bin");
        if bin.is_dir() {
            extra_path.push(bin.display().to_string());
        }
    }
    if !extra_path.is_empty() {
        if !cfg.tool_search_path.is_empty() {
            extra_path.push(std::mem::take(&mut cfg.tool_search_path));
        }
        cfg.tool_search_path = extra_path.join(":");
    }
}
