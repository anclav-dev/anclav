//! The bridge's runner for its mode and this computer (ADR 0030, ADR 0038):
//! unrestricted runs as the person; Restricted runs in the system's cage, Seatbelt on
//! macOS, bubblewrap with Landlock on Linux (the VMM itself is the Landlock
//! helper there, started with `anclav_host_build::CAGE_EXEC_FLAG`).

use std::sync::Arc;

use anclav_domain::{HostBuildMode, Isolation};
use anclav_host_build::{BuildRunner, Cage, LocalFullMac, LocalFullMacConfig, detect_cage};
use anclav_vmm_protocol::HostBuildSpec;

/// Computes the ADR 0038 [`Isolation`] level for `mode` on this computer.
pub fn detect_isolation(mode: HostBuildMode) -> Isolation {
    match mode {
        HostBuildMode::Full => Isolation::Uncaged,
        HostBuildMode::Restricted | HostBuildMode::Off => match detect_cage() {
            Cage::None => Isolation::NoCage,
            Cage::Seatbelt | Cage::Bubblewrap => Isolation::Caged,
        },
    }
}

/// Builds the runner for `spec`'s mode: `LocalFullMac` for `Full`, the cage
/// of this system for `Restricted`.
pub fn make_runner(spec: &HostBuildSpec) -> Arc<dyn BuildRunner> {
    match spec.effective_mode() {
        HostBuildMode::Full => {
            let mut cfg = LocalFullMacConfig::new(
                spec.host_home.clone(),
                spec.host_username.clone(),
                spec.host_hostname.clone(),
            );
            cfg.developer_dir.clone_from(&spec.developer_dir);
            cfg.cargo_home.clone_from(&spec.cargo_home_readonly);
            cfg.tool_dirs.clone_from(&spec.tool_dirs);
            if let Some(ref path) = spec.tool_search_path {
                cfg.tool_search_path.clone_from(path);
            }
            Arc::new(LocalFullMac::new(cfg))
        }
        HostBuildMode::Restricted | HostBuildMode::Off => caged(spec),
    }
}

#[cfg(not(target_os = "linux"))]
fn caged(spec: &HostBuildSpec) -> Arc<dyn BuildRunner> {
    use anclav_host_build::{LocalSandboxedMac, LocalSandboxedMacConfig};

    let mut cfg = LocalSandboxedMacConfig::new(
        spec.scratch_root.clone(),
        spec.host_home.clone(),
        spec.host_username.clone(),
        spec.host_hostname.clone(),
    );
    cfg.anclav_home = Some(spec.anclav_home.clone());
    cfg.extra_readonly_roots.clone_from(&spec.extra_readonly_roots);
    cfg.developer_dir.clone_from(&spec.developer_dir);
    cfg.cargo_home_readonly.clone_from(&spec.cargo_home_readonly);
    cfg.rustup_home_readonly.clone_from(&spec.rustup_home_readonly);
    cfg.tool_dirs.clone_from(&spec.tool_dirs);
    if let Some(ref path) = spec.tool_search_path {
        cfg.tool_search_path.clone_from(path);
    }
    Arc::new(LocalSandboxedMac::new(cfg))
}

#[cfg(target_os = "linux")]
fn caged(spec: &HostBuildSpec) -> Arc<dyn BuildRunner> {
    use anclav_host_build::{LocalSandboxedLinux, LocalSandboxedLinuxConfig};

    let mut cfg = LocalSandboxedLinuxConfig::new(
        spec.scratch_root.clone(),
        spec.host_home.clone(),
        spec.host_username.clone(),
        spec.host_hostname.clone(),
    );
    cfg.anclav_home = Some(spec.anclav_home.clone());
    cfg.extra_readonly_roots.clone_from(&spec.extra_readonly_roots);
    cfg.cargo_home_readonly.clone_from(&spec.cargo_home_readonly);
    cfg.rustup_home_readonly.clone_from(&spec.rustup_home_readonly);
    cfg.tool_dirs.clone_from(&spec.tool_dirs);
    cfg.helper = helper::this_program();
    if cfg.helper.is_none() {
        tracing::warn!(
            target: "anclav_host_bridge",
            "host-build: no Landlock helper, runs are caged by bubblewrap alone"
        );
    }
    Arc::new(LocalSandboxedLinux::new(cfg))
}

/// Current executable as the cage's Landlock helper when it loads libkrun (e.g. `anclav-vmm`).
#[cfg(target_os = "linux")]
mod helper {
    use std::fs;
    use std::path::{Path, PathBuf};

    use anclav_host_build::CageHelper;

    /// The name the VMM loads libkrun by (its soname): the helper finds it beside itself.
    const LIBKRUN: &str = "libkrun.so.1";

    /// The process's own program and the libkrun it loaded (wherever it came from:
    /// beside it in a release, the build folder in development).
    pub(super) fn this_program() -> Option<CageHelper> {
        let exe = fs::canonicalize("/proc/self/exe").ok()?;
        let maps = fs::read_to_string("/proc/self/maps").ok()?;
        let libkrun = loaded(&maps, LIBKRUN)?;
        Some(CageHelper {
            exe,
            beside: vec![(libkrun, LIBKRUN.to_owned())],
        })
    }

    /// The file of the loaded library whose name starts with `soname`, as
    /// `/proc/self/maps` lists it (the path is the rest of a line from its
    /// first `/`: no field before it has one, and the path may hold spaces).
    pub(super) fn loaded(maps: &str, soname: &str) -> Option<PathBuf> {
        maps.lines()
            .filter(|line| !line.ends_with(" (deleted)"))
            .filter_map(|line| line.find('/').map(|at| &line[at..]))
            .map(Path::new)
            .find(|path| {
                path.is_absolute()
                    && path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with(soname))
            })
            .map(Path::to_path_buf)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_loaded_libkrun_is_found_by_its_soname() {
            let maps = "7f00-7f01 r-xp 00000000 08:01 12 /usr/lib/x86_64-linux-gnu/libc.so.6\n\
                        7f02-7f03 r-xp 00000000 08:01 13    /opt/my apps/libkrun.so.1.17.0\n\
                        7f04-7f05 rw-p 00000000 00:00 0 [heap]\n";
            assert_eq!(
                loaded(maps, LIBKRUN),
                Some(PathBuf::from("/opt/my apps/libkrun.so.1.17.0"))
            );
            assert_eq!(loaded("7f04-7f05 rw-p 00000000 00:00 0 [heap]\n", LIBKRUN), None);
        }
    }
}
