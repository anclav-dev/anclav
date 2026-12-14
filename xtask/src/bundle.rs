//! `cargo xtask bundle-parts`: what the app bundle carries besides the app, staged
//! for `tauri build` (`apps/desktop/tauri.conf.json` names these paths):
//!
//! - `anclav`, the command line: ssh runs it as `ProxyCommand` (`anclav proxy
//!   <socket>`), so a copied ssh command works from any terminal;
//! - `anclav-vmm`, signed with the hypervisor entitlement (macOS refuses to make
//!   a VM otherwise), next to the app in `Contents/MacOS`;
//! - the patched `libkrun.1.dylib` for `Contents/Frameworks` (the VMM's rpath
//!   looks there);
//! - `extensions/session-transfer`, the zero-build browser extension (with its
//!   `_locales/*/messages.json` catalogs) for `Contents/Resources/extensions/session-transfer`;
//! - `server-parts`, the Linux remote parts (`parts.json` + `anclav-remote-*.tar.gz`)
//!   for `Contents/Resources/server-parts`.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::build::{Flavour, codesign, resolve_sign_identity};

/// Where the parts are staged; `tauri.conf.json` reads them from here.
pub const STAGE: &str = "build/app";
const LIBKRUN: &str = "libkrun.1.dylib";
const BUNDLE_FRAMEWORKS_RPATH: &str = "@executable_path/../Frameworks";
const LIB_DIR: &str = "build/libkrun/lib";
const BINARIES: [&str; 2] = ["anclav", "anclav-vmm"];
const VMM_ENTITLEMENTS: &str = "crates/vmm/hvf-entitlements.plist";
const EXTENSION_SUBPATH: &str = "extensions/session-transfer";
const REMOTE_PARTS_SRC: &str = "build/remote";
const SERVER_PARTS_SUBPATH: &str = "server-parts";
const PARTS_MANIFEST: &str = "parts.json";
const REMOTE_PART_PREFIX: &str = "anclav-remote-";
const REMOTE_PART_SUFFIX: &str = ".tar.gz";
const EXTENSION_FILES: [&str; 10] = [
    "manifest.json",
    "manifest.firefox.json",
    "background.js",
    "helpers.js",
    "popup.html",
    "popup.css",
    "popup-icons.js",
    "popup-ui.js",
    "popup.js",
    "README.md",
];
const EXTENSION_FIREFOX_DIR: &str = "firefox";
const EXTENSION_FIREFOX_FILES: [&str; 8] = [
    "manifest.json",
    "background.js",
    "helpers.js",
    "popup.html",
    "popup.css",
    "popup-icons.js",
    "popup-ui.js",
    "popup.js",
];
const EXTENSION_LOCALES_DIR: &str = "_locales";
const EXTENSION_LOCALES: [&str; 6] = ["en", "ru", "es", "zh_CN", "ja", "ko"];
const EXTENSION_LOCALE_FILE: &str = "messages.json";
const EXTENSION_ICONS_DIR: &str = "icons";
const EXTENSION_ICONS: [&str; 4] = ["icon-16.png", "icon-32.png", "icon-48.png", "icon-128.png"];

/// The patched libkrun: `LIBKRUN_DIR`, this checkout's build, or (a `git worktree`)
/// the main checkout's, as `crates/vmm/build.rs` finds it.
fn libkrun_dir(root: &Path) -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os("LIBKRUN_DIR") {
        return Ok(PathBuf::from(dir));
    }
    let own = root.join(LIB_DIR);
    if own.join(LIBKRUN).exists() {
        return Ok(own);
    }
    let out = Command::new("git")
        .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .current_dir(root)
        .output()?;
    let common = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    let main = common.parent().map(|m| m.join(LIB_DIR));
    main.filter(|d| d.join(LIBKRUN).exists())
        .context("no patched libkrun: run third_party/libkrun/build.sh")
}

fn require_regular_dir(path: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(path).with_context(|| format!("stat {}", path.display()))?;
    if !meta.file_type().is_dir() {
        bail!("{} must be a regular directory (not a symlink)", path.display());
    }
    Ok(())
}

fn require_regular_file(path: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(path).with_context(|| format!("stat {}", path.display()))?;
    if !meta.file_type().is_file() {
        bail!("{} must be a regular file (not a symlink)", path.display());
    }
    Ok(())
}

fn validate_extension_tree(dir: &Path, files: &[&str]) -> Result<()> {
    require_regular_dir(dir)?;
    for name in files {
        require_regular_file(&dir.join(name))?;
    }
    let locales = dir.join(EXTENSION_LOCALES_DIR);
    require_regular_dir(&locales)?;
    for lang in EXTENSION_LOCALES {
        let lang_dir = locales.join(lang);
        require_regular_dir(&lang_dir)?;
        require_regular_file(&lang_dir.join(EXTENSION_LOCALE_FILE))?;
    }
    let icons = dir.join(EXTENSION_ICONS_DIR);
    require_regular_dir(&icons)?;
    for icon in EXTENSION_ICONS {
        require_regular_file(&icons.join(icon))?;
    }
    Ok(())
}

fn copy_extension_tree(src: &Path, dst: &Path, files: &[&str]) -> Result<()> {
    fs::create_dir_all(dst).with_context(|| format!("create {}", dst.display()))?;
    for name in files {
        let from = src.join(name);
        fs::copy(&from, dst.join(name)).with_context(|| format!("copy {}", from.display()))?;
    }
    let locales_src = src.join(EXTENSION_LOCALES_DIR);
    let locales_dst = dst.join(EXTENSION_LOCALES_DIR);
    for lang in EXTENSION_LOCALES {
        let from = locales_src.join(lang).join(EXTENSION_LOCALE_FILE);
        let to_dir = locales_dst.join(lang);
        fs::create_dir_all(&to_dir).with_context(|| format!("create {}", to_dir.display()))?;
        fs::copy(&from, to_dir.join(EXTENSION_LOCALE_FILE))
            .with_context(|| format!("copy {}", from.display()))?;
    }
    let icons_src = src.join(EXTENSION_ICONS_DIR);
    let icons_dst = dst.join(EXTENSION_ICONS_DIR);
    fs::create_dir_all(&icons_dst).with_context(|| format!("create {}", icons_dst.display()))?;
    for icon in EXTENSION_ICONS {
        let from = icons_src.join(icon);
        fs::copy(&from, icons_dst.join(icon)).with_context(|| format!("copy {}", from.display()))?;
    }
    Ok(())
}

/// Copies the zero-build browser session-transfer extension files (including the
/// ready-to-load `firefox/` subfolder) and locale catalogs into
/// `build/app/extensions/session-transfer`, replacing any stale directory so no
/// stray or test files enter the release bundle. Rejects symlinked source or
/// stage paths.
fn stage_extension(root: &Path, stage: &Path) -> Result<()> {
    if let Ok(meta) = fs::symlink_metadata(stage)
        && !meta.file_type().is_dir()
    {
        bail!("{} must be a regular directory (not a symlink)", stage.display());
    }
    let src = root.join(EXTENSION_SUBPATH);
    validate_extension_tree(&src, &EXTENSION_FILES)?;
    let firefox_src = src.join(EXTENSION_FIREFOX_DIR);
    validate_extension_tree(&firefox_src, &EXTENSION_FIREFOX_FILES)?;
    let dst = stage.join(EXTENSION_SUBPATH);
    if let Some(parent) = dst.parent()
        && let Ok(meta) = fs::symlink_metadata(parent)
        && !meta.file_type().is_dir()
    {
        bail!("{} must be a regular directory (not a symlink)", parent.display());
    }
    if let Ok(meta) = fs::symlink_metadata(&dst) {
        if meta.file_type().is_dir() {
            fs::remove_dir_all(&dst).with_context(|| format!("remove stale {}", dst.display()))?;
        } else {
            fs::remove_file(&dst).with_context(|| format!("remove stale {}", dst.display()))?;
        }
    }
    copy_extension_tree(&src, &dst, &EXTENSION_FILES)?;
    copy_extension_tree(
        &firefox_src,
        &dst.join(EXTENSION_FIREFOX_DIR),
        &EXTENSION_FIREFOX_FILES,
    )?;
    Ok(())
}

fn is_allowed_part_name(name: &str) -> bool {
    name.starts_with(REMOTE_PART_PREFIX)
        && name.ends_with(REMOTE_PART_SUFFIX)
        && !name.starts_with('.')
        && !name.contains("..")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'+'))
}

fn reset_regular_dir(dir: &Path) -> Result<()> {
    match fs::symlink_metadata(dir) {
        Ok(meta) if !meta.file_type().is_dir() => {
            bail!("{} must be a regular directory (not a symlink)", dir.display());
        }
        Ok(_) => {
            fs::remove_dir_all(dir).with_context(|| format!("remove stale {}", dir.display()))?;
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e).with_context(|| format!("stat {}", dir.display())),
    }
    fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))
}

/// Stages Linux remote parts (`parts.json` and its allowlisted `anclav-remote-*.tar.gz`
/// tarballs) from `build/remote/` into `build/app/server-parts/`, always leaving a clean
/// directory even when remote parts have not been built yet. Rejects symlinks and path
/// traversal in both source and stage paths.
fn stage_server_parts(root: &Path, stage: &Path) -> Result<()> {
    if let Ok(meta) = fs::symlink_metadata(stage)
        && !meta.file_type().is_dir()
    {
        bail!("{} must be a regular directory (not a symlink)", stage.display());
    }
    let dst = stage.join(SERVER_PARTS_SUBPATH);
    if let Ok(meta) = fs::symlink_metadata(&dst)
        && !meta.file_type().is_dir()
    {
        bail!("{} must be a regular directory (not a symlink)", dst.display());
    }
    let src = root.join(REMOTE_PARTS_SRC);
    match fs::symlink_metadata(&src) {
        Err(e) if e.kind() == ErrorKind::NotFound => return reset_regular_dir(&dst),
        Err(e) => return Err(e).with_context(|| format!("stat {}", src.display())),
        Ok(meta) if !meta.file_type().is_dir() => {
            bail!("{} must be a regular directory (not a symlink)", src.display());
        }
        Ok(_) => {}
    }
    let manifest_path = src.join(PARTS_MANIFEST);
    match fs::symlink_metadata(&manifest_path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return reset_regular_dir(&dst),
        Err(e) => return Err(e).with_context(|| format!("stat {}", manifest_path.display())),
        Ok(meta) if !meta.file_type().is_file() => {
            bail!(
                "{} must be a regular file (not a symlink)",
                manifest_path.display()
            );
        }
        Ok(_) => {}
    }
    let bytes = fs::read(&manifest_path).with_context(|| format!("read {}", manifest_path.display()))?;
    let parsed: serde_json::Value =
        serde_json::from_slice(&bytes).with_context(|| format!("parse {}", manifest_path.display()))?;
    let parts = parsed
        .get("parts")
        .and_then(serde_json::Value::as_array)
        .with_context(|| format!("{} missing parts array", manifest_path.display()))?;
    let mut files = Vec::with_capacity(parts.len());
    for entry in parts {
        let name = entry
            .get("file")
            .and_then(serde_json::Value::as_str)
            .with_context(|| format!("{} entry missing file string", manifest_path.display()))?;
        if !is_allowed_part_name(name) {
            bail!("disallowed remote part file name in {PARTS_MANIFEST}: {name:?}");
        }
        require_regular_file(&src.join(name))?;
        files.push(name.to_owned());
    }
    reset_regular_dir(&dst)?;
    fs::copy(&manifest_path, dst.join(PARTS_MANIFEST))
        .with_context(|| format!("copy {}", manifest_path.display()))?;
    for name in &files {
        let from = src.join(name);
        fs::copy(&from, dst.join(name)).with_context(|| format!("copy {}", from.display()))?;
    }
    Ok(())
}

/// Extracts every `LC_RPATH` path entry from `otool -l` output.
pub(crate) fn parse_rpaths(otool_output: &str) -> Vec<String> {
    let mut rpaths = Vec::new();
    let mut in_rpath = false;
    for raw in otool_output.lines() {
        let line = raw.trim();
        if let Some(cmd) = line.strip_prefix("cmd ") {
            in_rpath = cmd.trim() == "LC_RPATH";
            continue;
        }
        if in_rpath && let Some(rest) = line.strip_prefix("path ") {
            let path = rest
                .rsplit_once(" (offset ")
                .map_or(rest, |(prefix, _)| prefix)
                .trim();
            if !path.is_empty() {
                rpaths.push(path.to_owned());
            }
            in_rpath = false;
        }
    }
    rpaths
}

fn is_bundle_rpath(rpath: &str) -> bool {
    rpath == "@executable_path" || rpath.starts_with("@executable_path/")
}

fn read_rpaths(binary: &Path) -> Result<Vec<String>> {
    let out = Command::new("otool")
        .args(["-l"])
        .arg(binary)
        .output()
        .with_context(|| format!("run otool -l on {}", binary.display()))?;
    if !out.status.success() {
        bail!("otool -l {} failed", binary.display());
    }
    Ok(parse_rpaths(&String::from_utf8_lossy(&out.stdout)))
}

/// Strips build-host `LC_RPATH` entries from `binary` before signing and
/// verifies only bundle-relative `@executable_path` rpaths remain.
fn strip_non_bundle_rpaths(binary: &Path) -> Result<()> {
    for rpath in read_rpaths(binary)? {
        if !is_bundle_rpath(&rpath) {
            let status = Command::new("install_name_tool")
                .args(["-delete_rpath", &rpath])
                .arg(binary)
                .status()
                .with_context(|| format!("delete rpath {rpath:?} from {}", binary.display()))?;
            if !status.success() {
                bail!(
                    "install_name_tool -delete_rpath {rpath:?} failed on {}",
                    binary.display()
                );
            }
        }
    }
    let remaining = read_rpaths(binary)?;
    if !remaining.iter().any(|r| r == BUNDLE_FRAMEWORKS_RPATH) {
        bail!(
            "{} is missing required rpath {BUNDLE_FRAMEWORKS_RPATH} (found {remaining:?})",
            binary.display()
        );
    }
    for rpath in &remaining {
        if !is_bundle_rpath(rpath) || rpath.contains("/Users/") {
            bail!("{} still carries non-bundle LC_RPATH {rpath:?}", binary.display());
        }
    }
    Ok(())
}

/// Copies the signed release builds (made by `cargo xtask build`), libkrun, and
/// the browser extension into the stage, strips build-host `LC_RPATH` entries
/// from `anclav-vmm`, signs the binaries with the resolved signing identity
/// (keeping the VMM's hypervisor entitlement), then checks the VMM still
/// carries its entitlement.
pub fn stage(root: &Path) -> Result<()> {
    let identity = resolve_sign_identity(Flavour::Release)?;
    let stage = root.join(STAGE);
    fs::create_dir_all(&stage)?;
    for name in BINARIES {
        let from = root.join("target/release").join(name);
        fs::copy(&from, stage.join(name)).with_context(|| format!("copy {}", from.display()))?;
    }
    let lib = libkrun_dir(root)?.join(LIBKRUN);
    let staged_lib = stage.join(LIBKRUN);
    fs::copy(&lib, &staged_lib).with_context(|| format!("copy {}", lib.display()))?;
    stage_extension(root, &stage)?;
    stage_server_parts(root, &stage)?;
    let staged_vmm = stage.join("anclav-vmm");
    strip_non_bundle_rpaths(&staged_vmm)?;
    let entitlements = root.join(VMM_ENTITLEMENTS);
    codesign(&stage.join("anclav"), &identity, None)?;
    codesign(&staged_vmm, &identity, Some(&entitlements))?;
    codesign(&staged_lib, &identity, None)?;
    let out = Command::new("codesign")
        .args(["-d", "--entitlements", "-", "--xml"])
        .arg(&staged_vmm)
        .output()?;
    if !String::from_utf8_lossy(&out.stdout).contains("com.apple.security.hypervisor") {
        bail!("the staged anclav-vmm lost its hypervisor entitlement");
    }
    eprintln!(
        "staged anclav, anclav-vmm, {LIBKRUN} (signed with {identity:?}), {EXTENSION_SUBPATH} and {SERVER_PARTS_SUBPATH} in {STAGE}"
    );
    Ok(())
}

#[cfg(test)]
#[path = "bundle_tests.rs"]
mod tests;
