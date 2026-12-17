//! The environment of a sandboxed build ([ADR 0030]): cleared, then the runner's
//! fixed set, the same for every program.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::runner::{LocalSandboxedMacConfig, canonicalize_if_exists, collect_readonly_roots};
use crate::runner_proc::ToolchainLinks;
use crate::seatbelt_paths::SYSTEM_EXEC_SUBPATHS;
use crate::snapshot::ProjectSnapshot;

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
    cmd.env("HOME", snapshot.scratch_home());
    cmd.env("TMPDIR", snapshot.scratch_tmp());
    cmd.env("USER", "user");
    cmd.env("LOGNAME", "user");
    // Neither the Mac's locale nor its time zone reaches what the guest's code prints.
    cmd.envs([("LANG", "C.UTF-8"), ("LC_ALL", "C.UTF-8"), ("TZ", "UTC")]);
    cmd.env("NPM_CONFIG_OFFLINE", "true");
    cmd.env("NPM_CONFIG_CACHE", snapshot.scratch_home().join(".npm"));

    // Any program may start cargo (a build phase, a script): offline, its own homes.
    cmd.env("CARGO_NET_OFFLINE", "true");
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
