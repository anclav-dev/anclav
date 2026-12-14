//! Transparent `/usr/local/bin` PATH shims for the opt-in host build bridge.
//!
//! When enabled on a run boot, installs neutral symlinks for Apple toolchain
//! commands (`xcodebuild`, `xcrun`, `swift`, `codesign`, `open`) pointing at
//! `/usr/local/bin/host-build`, without overwriting any real binary or
//! unrelated symlink already present there. When disabled, removes only
//! symlinks pointing at `/usr/local/bin/host-build`.

#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "called from run on Linux; unit-tested on all hosts")
)]

use std::fs;
use std::io;
use std::os::unix::fs::symlink;
use std::path::{Component, Path};

/// Neutral Apple-toolchain command names shimmed into `/usr/local/bin`.
pub const SHIM_NAMES: &[&str] = &["xcodebuild", "xcrun", "swift", "codesign", "open"];
/// Directory where transparent PATH shims live inside the guest.
pub const SHIM_DIR: &str = "/usr/local/bin";
/// Target symlink path for all transparent host-build shims.
pub const SHIM_TARGET: &str = "/usr/local/bin/host-build";

/// Returns the matching shim tool name when `argv0`'s basename is one of [`SHIM_NAMES`].
pub fn shim_tool_from_argv0(argv0: &str) -> Option<&'static str> {
    let name = Path::new(argv0).file_name()?.to_str()?;
    SHIM_NAMES.iter().copied().find(|&tool| tool == name)
}

/// Infers `<project>` and optional relative subdirectory beneath it when `cwd` is under `~/work/<project>`.
pub fn infer_project_and_cwd(cwd: &Path, home: &Path) -> Option<(String, Option<String>)> {
    let work_root = home.join("work");
    if let Some(pair) = project_and_cwd_under_root(cwd, &work_root) {
        return Some(pair);
    }
    let canonical_root = fs::canonicalize(&work_root).ok()?;
    let canonical_cwd = fs::canonicalize(cwd).ok()?;
    project_and_cwd_under_root(&canonical_cwd, &canonical_root)
}

/// Infers `<project>` when `cwd` is `~/work/<project>` or any subdirectory beneath it.
#[cfg(test)]
pub fn infer_project_from_cwd(cwd: &Path, home: &Path) -> Option<String> {
    infer_project_and_cwd(cwd, home).map(|(project, _)| project)
}

pub(crate) fn validate_project_arg(value: &str) -> Result<String, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." || trimmed.contains(['/', '\\', '\0']) {
        return Err("invalid project name".to_owned());
    }
    Ok(trimmed.to_owned())
}

fn project_and_cwd_under_root(cwd: &Path, work_root: &Path) -> Option<(String, Option<String>)> {
    let rel = cwd.strip_prefix(work_root).ok()?;
    let mut comps = rel.components();
    let Component::Normal(first) = comps.next()? else {
        return None;
    };
    let name = validate_project_arg(first.to_str()?).ok()?;
    let mut sub_parts = Vec::new();
    for comp in comps {
        let Component::Normal(seg) = comp else {
            return None;
        };
        sub_parts.push(seg.to_str()?);
    }
    let cwd_rel = (!sub_parts.is_empty()).then(|| sub_parts.join("/"));
    Some((name, cwd_rel))
}

/// Synchronizes `/usr/local/bin` host-build shims according to `enabled`.
pub fn sync(enabled: bool) -> io::Result<()> {
    sync_in(Path::new(SHIM_DIR), Path::new(SHIM_TARGET), enabled)
}

/// Synchronizes host-build symlinks inside `dir` pointing at `target`.
pub fn sync_in(dir: &Path, target: &Path, enabled: bool) -> io::Result<()> {
    if enabled {
        fs::create_dir_all(dir)?;
    }
    for &name in SHIM_NAMES {
        let link_path = dir.join(name);
        if enabled {
            install_shim(&link_path, target)?;
        } else {
            remove_shim_if_ours(&link_path, target)?;
        }
    }
    Ok(())
}

fn install_shim(link_path: &Path, target: &Path) -> io::Result<()> {
    match fs::symlink_metadata(link_path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => symlink(target, link_path),
        Ok(meta) if meta.file_type().is_symlink() => {
            // Only leave our own symlink in place; never clobber an unrelated symlink.
            Ok(())
        }
        // Never overwrite a real installed binary or directory.
        Ok(_) => Ok(()),
        Err(e) => Err(e),
    }
}

fn remove_shim_if_ours(link_path: &Path, target: &Path) -> io::Result<()> {
    match fs::symlink_metadata(link_path) {
        Ok(meta) if meta.file_type().is_symlink() => {
            if fs::read_link(link_path).ok().as_deref() == Some(target) {
                fs::remove_file(link_path)?;
            }
            Ok(())
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Ok(_) => Ok(()),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests fail by panicking")]
mod tests {
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn sync_in_installs_cleans_and_preserves_existing_real_binaries() {
        let tmp = TempDir::new().unwrap();
        let bin_dir = tmp.path().join("bin");
        let target = Path::new(SHIM_TARGET);
        fs::create_dir_all(&bin_dir).unwrap();

        // Pre-existing real binary (`swift`) and unrelated symlink (`open`) must never be overwritten or removed.
        let real_swift = bin_dir.join("swift");
        fs::write(&real_swift, b"#!/bin/sh\necho real-swift\n").unwrap();
        let other_link = bin_dir.join("open");
        symlink("/usr/bin/xdg-open", &other_link).unwrap();

        sync_in(&bin_dir, target, true).unwrap();

        for name in ["xcodebuild", "xcrun", "codesign"] {
            let link = bin_dir.join(name);
            assert!(fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
            assert_eq!(fs::read_link(&link).unwrap(), target);
        }
        assert!(
            !fs::symlink_metadata(&real_swift)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            fs::read_link(&other_link).unwrap(),
            Path::new("/usr/bin/xdg-open")
        );

        // Re-running enable is idempotent.
        sync_in(&bin_dir, target, true).unwrap();

        // Disabling removes only our symlinks and preserves both the real binary and unrelated symlink.
        sync_in(&bin_dir, target, false).unwrap();
        for name in ["xcodebuild", "xcrun", "codesign"] {
            assert!(!bin_dir.join(name).exists());
        }
        assert!(real_swift.is_file());
        assert_eq!(
            fs::read_link(&other_link).unwrap(),
            Path::new("/usr/bin/xdg-open")
        );
    }

    #[test]
    fn shim_tool_from_argv0_recognizes_all_shims_and_rejects_others() {
        for &name in SHIM_NAMES {
            assert_eq!(shim_tool_from_argv0(name), Some(name));
            assert_eq!(
                shim_tool_from_argv0(&format!("/usr/local/bin/{name}")),
                Some(name)
            );
        }
        assert_eq!(shim_tool_from_argv0("/usr/local/bin/host-build"), None);
        assert_eq!(shim_tool_from_argv0("/usr/local/bin/guest-agent"), None);
    }
}
