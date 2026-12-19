//! macOS developer-directory lookup, SDK lookup, and `/usr/bin` stub filtering
//! for [`crate::discover`].
//!
//! On macOS, `/usr/bin` ships shim binaries (`java`, `xcrun`, `xcodebuild`,
//! `swift`, `python3`, `git`, `make`) even when no JDK, Xcode, or Command Line
//! Tools are installed. Accepting them blindly produces false positives and can
//! trigger the macOS GUI install prompt when invoked.

use std::ffi::OsStr;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::discover::{Probe, is_program};
use crate::discover_version::version_in_path;

/// System directory holding Apple shim binaries on macOS.
pub(crate) const MACOS_STUB_DIR: &str = "/usr/bin";
/// Apple's launcher of its developer tools.
pub(crate) const XCRUN: &str = "/usr/bin/xcrun";
/// Tool reporting the selected macOS developer directory without GUI prompts.
const XCODE_SELECT: &str = "/usr/bin/xcode-select";
/// macOS helper printing the active JDK home when one is installed.
const JAVA_HOME_TOOL: &str = "/usr/libexec/java_home";
/// System-wide macOS JVM bundle directory.
const SYSTEM_JVMS_DIR: &str = "/Library/Java/JavaVirtualMachines";
/// Per-user macOS JVM bundle directory relative to `$HOME`.
const USER_JVMS_REL: &str = "Library/Java/JavaVirtualMachines";
/// Longest wait for one Apple lookup command.
const CMD_TIMEOUT: Duration = Duration::from_secs(5);
/// macOS `/usr/bin` shims dispatched by `xcselect` into the active developer directory.
const XCSELECT_STUBS: &[&str] = &["xcodebuild", "swift", "python3", "git", "make"];

/// Outcome of checking a single `PATH` candidate against macOS `/usr/bin` stubs.
#[derive(Debug)]
pub(crate) enum StubCheck {
    /// Not a stub, or backed by an installed developer directory: accept as-is.
    Accept,
    /// `/usr/bin/java` stub resolved to a real JDK (`jdk_home/bin/java`).
    Resolved {
        path: PathBuf,
        read_root: PathBuf,
        version: Option<String>,
    },
    /// Unbacked macOS stub: skip this entry and keep searching later `path_dirs`.
    Skip,
}

/// Reads an environment variable as an existing absolute directory.
pub(crate) fn env_abs_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.is_dir())
}

/// Resolves the active macOS developer directory once (`DEVELOPER_DIR` or
/// `/usr/bin/xcode-select -p`). Exits cleanly without a GUI prompt when absent.
pub(crate) fn active_developer_dir() -> Option<PathBuf> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    env_abs_dir("DEVELOPER_DIR").or_else(|| {
        let out = run_command_stdout(XCODE_SELECT, &["-p"], &[], CMD_TIMEOUT)?;
        let path = PathBuf::from(out);
        (path.is_absolute() && path.is_dir()).then_some(path)
    })
}

/// `xcrun --sdk <sdk> --show-sdk-path`, with a deadline; `None` when it says nothing.
pub(crate) fn apple_sdk_path(sdk: &str, developer_dir: Option<&Path>) -> Option<PathBuf> {
    let mut envs: Vec<(&str, &OsStr)> = Vec::new();
    if let Some(dev_dir) = developer_dir {
        envs.push(("DEVELOPER_DIR", dev_dir.as_os_str()));
    }
    let out = run_command_stdout(XCRUN, &["--sdk", sdk, "--show-sdk-path"], &envs, CMD_TIMEOUT)?;
    let path = PathBuf::from(out);
    (path.is_absolute() && path.is_dir()).then_some(path)
}

/// Checks whether a `PATH` candidate is a macOS `/usr/bin` stub and either
/// accepts, resolves (for `java`), or skips it.
pub(crate) fn check_macos_stub(probe: &Probe, candidate: &Path, name: &str) -> StubCheck {
    if !is_in_stub_dir(probe, candidate) {
        return StubCheck::Accept;
    }
    if name == "java" {
        return resolve_macos_java(probe).map_or(StubCheck::Skip, |(path, read_root, version)| {
            StubCheck::Resolved {
                path,
                read_root,
                version,
            }
        });
    }
    if name == "xcrun" {
        let valid = probe.apple_developer_dir.as_deref().is_some_and(Path::is_dir);
        return if valid { StubCheck::Accept } else { StubCheck::Skip };
    }
    if XCSELECT_STUBS.contains(&name) {
        let valid = probe
            .apple_developer_dir
            .as_deref()
            .is_some_and(|dev| developer_dir_has_tool(dev, name));
        return if valid { StubCheck::Accept } else { StubCheck::Skip };
    }
    StubCheck::Accept
}

fn is_in_stub_dir(probe: &Probe, path: &Path) -> bool {
    probe
        .macos_stub_dir
        .as_deref()
        .is_some_and(|stub_dir| path.parent() == Some(stub_dir))
}

fn developer_dir_has_tool(dev_dir: &Path, name: &str) -> bool {
    is_program(&dev_dir.join("usr/bin").join(name))
        || is_program(
            &dev_dir
                .join("Toolchains/XcodeDefault.xctoolchain/usr/bin")
                .join(name),
        )
}

/// Resolves a real macOS JDK home (`JAVA_HOME`, system/user `JavaVirtualMachines`,
/// or `/usr/libexec/java_home`) instead of accepting raw `/usr/bin/java`.
fn resolve_macos_java(probe: &Probe) -> Option<(PathBuf, PathBuf, Option<String>)> {
    if let Some(ref jdk_home) = probe.java_home
        && let Some(found) = real_jdk_java(probe, jdk_home)
    {
        return Some(found);
    }
    if probe.fixed_places
        && let Some(found) = find_jdk_in_jvm_bundles(probe, Path::new(SYSTEM_JVMS_DIR))
    {
        return Some(found);
    }
    if let Some(found) = find_jdk_in_jvm_bundles(probe, &probe.home.join(USER_JVMS_REL)) {
        return Some(found);
    }
    if cfg!(target_os = "macos")
        && probe.fixed_places
        && let Some(out) = run_command_stdout(
            JAVA_HOME_TOOL,
            &[],
            &[("HOME", probe.home.as_os_str())],
            CMD_TIMEOUT,
        )
        && let Some(found) = real_jdk_java(probe, Path::new(&out))
    {
        return Some(found);
    }
    None
}

fn find_jdk_in_jvm_bundles(probe: &Probe, jvms_dir: &Path) -> Option<(PathBuf, PathBuf, Option<String>)> {
    let mut entries: Vec<PathBuf> = fs::read_dir(jvms_dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    entries.sort_by(|a, b| b.cmp(a));
    for bundle in entries {
        let jdk_home = bundle.join("Contents/Home");
        if let Some(found) = real_jdk_java(probe, &jdk_home) {
            return Some(found);
        }
    }
    None
}

fn real_jdk_java(probe: &Probe, jdk_home: &Path) -> Option<(PathBuf, PathBuf, Option<String>)> {
    if !jdk_home.is_absolute() || !jdk_home.is_dir() {
        return None;
    }
    let java_bin = jdk_home.join("bin/java");
    if !is_program(&java_bin) || is_in_stub_dir(probe, &java_bin) {
        return None;
    }
    let real_bin = fs::canonicalize(&java_bin).ok()?;
    if is_in_stub_dir(probe, &real_bin) {
        return None;
    }
    let read_root = fs::canonicalize(jdk_home).unwrap_or_else(|_| jdk_home.to_path_buf());
    let version = version_in_path(&real_bin).or_else(|| version_in_path(&java_bin));
    Some((java_bin, read_root, version))
}

fn run_command_stdout(
    program: &str,
    args: &[&str],
    extra_env: &[(&str, &OsStr)],
    timeout: Duration,
) -> Option<String> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for &(key, val) in extra_env {
        cmd.env(key, val);
    }
    let mut child = cmd.spawn().ok()?;
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) | Err(_) => return None,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
        }
    }
    let mut out = String::new();
    child.stdout.take()?.read_to_string(&mut out).ok()?;
    let trimmed = out.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}
