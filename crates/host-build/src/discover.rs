//! Looking through this computer for its tools ([ADR 0037]): the catalogue's
//! places only ([`crate::discover_catalogue`]), each checked with a `stat`, and
//! one question to Apple's own tools for the SDKs. No program found is started:
//! versions come from where a tool lives (`versions/3.11.11`, `MacOSX15.2.sdk`)
//! or from an app's `Info.plist`. Cheap enough to run each time the person
//! opens the section; nothing runs in the background.
//!
//! [ADR 0037]: ../../docs/adr/0037-computer-tools.md

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub use crate::discover_catalogue::{CATALOGUE, Known, Locate, ToolKind, ToolSetId};
use crate::discover_macos::{self, MACOS_STUB_DIR, StubCheck, XCRUN, apple_sdk_path};
use crate::discover_version::{app_executable, app_version, version_in_path};

/// Where apps are.
const APPLICATIONS: &str = "/Applications";
/// Any execute bit.
const EXEC_BITS: u32 = 0o111;

/// A tool found on this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundTool {
    /// `<set>/<name>`: stable across searches.
    pub id: String,
    pub set: ToolSetId,
    pub name: String,
    pub kind: ToolKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// The program (an app's program inside it) or the folder.
    pub path: PathBuf,
    /// What the cage must be able to read for it: its own folder (an app, a
    /// toolchain, an SDK, a manager's home).
    pub read_root: PathBuf,
    /// Added by the person.
    #[serde(default)]
    pub custom: bool,
}

/// Where the search looks: the person's home and the folders of their `PATH`.
#[derive(Debug, Clone, Default)]
pub struct Probe {
    pub home: PathBuf,
    pub path_dirs: Vec<PathBuf>,
    /// Active macOS developer directory (`DEVELOPER_DIR` or `xcode-select -p`).
    pub apple_developer_dir: Option<PathBuf>,
    /// Ask `xcrun` for the SDKs (macOS with the developer tools).
    pub apple_sdks: bool,
    /// Check fixed system locations (off in hermetic unit tests).
    pub fixed_places: bool,
    /// Where apps are (`/Applications`; a test's folder).
    pub applications: PathBuf,
    /// Optional `RUSTUP_HOME` override (from environment on this computer).
    pub rustup_home: Option<PathBuf>,
    /// Optional `JAVA_HOME` override (from environment on this computer).
    pub java_home: Option<PathBuf>,
    /// Directory treated as macOS `/usr/bin` stubs (`/usr/bin` on macOS, `None` off macOS).
    pub(crate) macos_stub_dir: Option<PathBuf>,
}

impl Probe {
    /// The person's home and `PATH` as this process has them, absolute folders only.
    pub fn of_this_computer(home: &Path, path: &std::ffi::OsStr) -> Self {
        let apple_developer_dir = discover_macos::active_developer_dir();
        let apple_sdks =
            cfg!(target_os = "macos") && apple_developer_dir.is_some() && Path::new(XCRUN).is_file();
        Self {
            home: home.to_path_buf(),
            path_dirs: std::env::split_paths(path).filter(|d| d.is_absolute()).collect(),
            apple_developer_dir,
            apple_sdks,
            fixed_places: true,
            applications: PathBuf::from(APPLICATIONS),
            rustup_home: discover_macos::env_abs_dir("RUSTUP_HOME"),
            java_home: discover_macos::env_abs_dir("JAVA_HOME"),
            macos_stub_dir: cfg!(target_os = "macos").then(|| PathBuf::from(MACOS_STUB_DIR)),
        }
    }
}

/// Every catalogue tool this computer has, in the catalogue's order.
pub fn discover(probe: &Probe) -> Vec<FoundTool> {
    CATALOGUE.iter().filter_map(|known| find(probe, known)).collect()
}

fn find(probe: &Probe, known: &Known) -> Option<FoundTool> {
    let (path, read_root, version) = match known.locate {
        Locate::OnPath(name) => find_on_path(probe, name)?,
        Locate::App(bundle) => {
            let mut candidates = vec![probe.applications.join(bundle)];
            if !probe.home.as_os_str().is_empty() {
                candidates.push(probe.home.join("Applications").join(bundle));
            }
            let (app, program) = candidates
                .into_iter()
                .find_map(|app| app_executable(&app).map(|prog| (app, prog)))?;
            (program, app.clone(), app_version(&app))
        }
        Locate::AppleDeveloperApp(rel) => {
            let mut candidates = Vec::new();
            if let Some(dev_dir) = &probe.apple_developer_dir {
                candidates.push(dev_dir.join(rel));
            }
            candidates.push(probe.applications.join("Xcode.app/Contents/Developer").join(rel));
            if !probe.home.as_os_str().is_empty() {
                candidates.push(
                    probe
                        .home
                        .join("Applications/Xcode.app/Contents/Developer")
                        .join(rel),
                );
            }
            if probe.fixed_places {
                candidates.push(Path::new("/Applications/Xcode.app/Contents/Developer").join(rel));
            }
            let (app, program) = candidates
                .into_iter()
                .find_map(|app| app_executable(&app).map(|prog| (app, prog)))?;
            (program, app.clone(), app_version(&app))
        }
        Locate::HomeDir(dir) => {
            let folder = if dir == ".rustup/toolchains" {
                let root = probe
                    .rustup_home
                    .as_ref()
                    .filter(|p| p.is_absolute())
                    .map_or_else(|| probe.home.join(dir), |h| h.join("toolchains"));
                dir_has_entries(&root).then_some(root)?
            } else {
                let folder = probe.home.join(dir);
                folder.is_dir().then_some(folder)?
            };
            (folder.clone(), folder, None)
        }
        Locate::Fixed(places) => {
            if !probe.fixed_places {
                return None;
            }
            let place = places.iter().map(PathBuf::from).find(|p| p.exists())?;
            if place.extension().is_some_and(|e| e == "app") {
                (app_executable(&place)?, place.clone(), app_version(&place))
            } else {
                (place.clone(), place, None)
            }
        }
        Locate::AppleSdk(sdk) => {
            if !probe.apple_sdks || probe.apple_developer_dir.is_none() {
                return None;
            }
            let path = apple_sdk_path(sdk, probe.apple_developer_dir.as_deref())?;
            let version = version_in_path(&path);
            (path.clone(), path, version)
        }
    };
    Some(FoundTool {
        id: format!("{}/{}", known.set.as_str(), known.name),
        set: known.set,
        name: known.name.to_owned(),
        kind: known.kind,
        version,
        path,
        read_root,
        custom: false,
    })
}

/// The first real executable named `name` in `probe.path_dirs`, skipping
/// unbacked macOS `/usr/bin` stubs so later entries (such as Homebrew) are found.
fn find_on_path(probe: &Probe, name: &str) -> Option<(PathBuf, PathBuf, Option<String>)> {
    let home = fs::canonicalize(&probe.home).unwrap_or_else(|_| probe.home.clone());
    for dir in &probe.path_dirs {
        let candidate = dir.join(name);
        if !is_program(&candidate) {
            continue;
        }
        match discover_macos::check_macos_stub(probe, &candidate, name) {
            StubCheck::Accept => {
                let Ok(real) = fs::canonicalize(&candidate) else {
                    continue;
                };
                let root = program_root(&real, Some(&home));
                return Some((candidate, root, version_in_path(&real)));
            }
            StubCheck::Resolved {
                path,
                read_root,
                version,
            } => return Some((path, read_root, version)),
            StubCheck::Skip => {}
        }
    }
    None
}

/// True when `path` is a directory containing at least one non-hidden entry.
fn dir_has_entries(path: &Path) -> bool {
    fs::read_dir(path).ok().is_some_and(|entries| {
        entries
            .flatten()
            .any(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
    })
}

pub(crate) fn is_program(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & EXEC_BITS != 0)
}

/// The folder a program belongs to: its install's root (`…/bin/x` → `…`),
/// so the cage reads its libraries beside it, never climbing into a broad or
/// sensitive parent (`~`, `~/.cargo`, `~/.local`, `/opt`, `/opt/homebrew`,
/// `/usr/local`, `/usr`, `/`).
fn program_root(real: &Path, home: Option<&Path>) -> PathBuf {
    let dir = real.parent().unwrap_or(real);
    let root = if dir.file_name().is_some_and(|n| n == "bin") {
        dir.parent().unwrap_or(dir)
    } else {
        dir
    };
    let unsafe_root = root == Path::new("/")
        || root == Path::new("/usr")
        || root == Path::new("/usr/local")
        || root == Path::new("/opt")
        || root == Path::new("/opt/homebrew")
        || home.is_some_and(|h| root == h || root == h.join(".cargo") || root == h.join(".local"))
        || (home.is_none() && root.file_name().is_some_and(|n| n == ".cargo" || n == ".local"));
    if unsafe_root {
        let broad_dir = dir == Path::new("/usr/bin")
            || dir == Path::new("/bin")
            || dir == Path::new("/usr/local/bin")
            || dir == Path::new("/opt/bin")
            || home.is_some_and(|h| dir == h);
        if broad_dir {
            real.to_path_buf()
        } else {
            dir.to_path_buf()
        }
    } else {
        root.to_path_buf()
    }
}

/// A tool of the person's own: a program file, a library folder or an SDK folder.
pub fn custom_tool(kind: ToolKind, path: &Path, name: &str) -> Option<FoundTool> {
    let real = fs::canonicalize(path).ok()?;
    let fits = match kind {
        ToolKind::Program => is_program(&real) || real.extension().is_some_and(|e| e == "app"),
        ToolKind::Library | ToolKind::Sdk | ToolKind::Manager => real.is_dir(),
    };
    if !fits || !crate::tools::is_plain_name(name) {
        return None;
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|h| fs::canonicalize(&h).unwrap_or(h));
    // An app picked as a program runs its own program inside.
    let (path, read_root) = match real.extension() {
        Some(ext) if ext == "app" && kind == ToolKind::Program => (app_executable(&real)?, real.clone()),
        _ if real.is_dir() => (real.clone(), real.clone()),
        _ => (real.clone(), program_root(&real, home.as_deref())),
    };
    Some(FoundTool {
        id: format!("{}/{name}", ToolSetId::Custom.as_str()),
        set: ToolSetId::Custom,
        name: name.to_owned(),
        kind,
        version: version_in_path(&real),
        path,
        read_root,
        custom: true,
    })
}

/// Selects enabled runnable programs and deduplicated read-only cage roots from
/// `discovered` and `custom` tools according to `is_enabled(tool_id)`.
pub fn select_enabled_tools<F>(
    discovered: &[FoundTool],
    custom: &[(ToolKind, &Path, &str)],
    mut is_enabled: F,
) -> (Vec<FoundTool>, Vec<PathBuf>)
where
    F: FnMut(&str) -> bool,
{
    let mut all: Vec<FoundTool> = discovered.to_vec();
    for &(kind, path, name) in custom {
        if let Some(found) = custom_tool(kind, path, name) {
            all.push(found);
        }
    }
    let mut enabled_programs = Vec::new();
    let mut seen_roots = std::collections::BTreeSet::new();
    let mut read_roots = Vec::new();
    for tool in all {
        if !is_enabled(&tool.id) {
            continue;
        }
        if seen_roots.insert(tool.read_root.clone()) {
            read_roots.push(tool.read_root.clone());
        }
        if tool.kind == ToolKind::Program {
            enabled_programs.push(tool);
        }
    }
    (enabled_programs, read_roots)
}

#[cfg(test)]
#[path = "discover_tests.rs"]
mod tests;

#[cfg(test)]
mod app_discovery_tests {
    use super::*;

    fn write_app(bundle: &Path, exe: &str, version: &str) {
        let macos = bundle.join("Contents/MacOS");
        fs::create_dir_all(&macos).unwrap();
        fs::write(macos.join(exe), "#!/bin/sh\n").unwrap();
        fs::write(
            bundle.join("Contents/Info.plist"),
            format!(
                "<plist><dict><key>CFBundleExecutable</key><string>{exe}</string>\
                 <key>CFBundleShortVersionString</key><string>{version}</string></dict></plist>"
            ),
        )
        .unwrap();
    }

    #[test]
    fn finds_user_applications_and_simulator_from_developer_dir() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let sys_apps = dir.path().join("Applications");
        let dev_dir = dir.path().join("Xcode-16.app/Contents/Developer");
        fs::create_dir_all(&sys_apps).unwrap();
        write_app(&home.join("Applications/Blender.app"), "Blender", "4.3");
        write_app(&dev_dir.join("Applications/Simulator.app"), "Simulator", "16.1");
        let probe = Probe {
            home,
            applications: sys_apps,
            apple_developer_dir: Some(dev_dir),
            ..Probe::default()
        };
        let found = discover(&probe);
        assert!(
            found
                .iter()
                .any(|t| t.id == "blender/Blender" && t.version.as_deref() == Some("4.3"))
        );
        assert!(
            found
                .iter()
                .any(|t| t.id == "apple/Simulator" && t.version.as_deref() == Some("16.1"))
        );
    }
}
