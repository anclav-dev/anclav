//! In-app macOS `.app` update staging, verification, atomic swap, and relaunch.
//!
//! Keeps running `anclav-vmm` processes completely untouched across UI restarts:
//! only `anclav.app` is replaced once the Ed25519-signed `app-update.json` and
//! SHA-256-verified `.app.tar.gz` have been extracted and verified (`codesign`
//! + `com.apple.security.hypervisor` entitlement on `anclav-vmm`).

use std::fs;
use std::path::{Path, PathBuf};
#[cfg(any(target_os = "macos", test))]
use std::process::Command;
use std::process::Stdio;

#[path = "app_update_state.rs"]
mod state;

pub use self::state::{APP_UPDATE_EVENT, AppUpdateProgress, AppUpdates};
use crate::error::{Code, CommandError, CommandResult};

/// Locates the running `.app` bundle on macOS (or writable `$APPIMAGE` on Linux).
/// Returns `None` for read-only mounts, `.deb` system packages, or `cargo run`
/// dev binaries so they never self-corrupt.
pub fn current_installable_app_bundle() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let exe = std::env::current_exe().ok()?;
        installable_app_bundle_for(&exe)
    }
    #[cfg(target_os = "linux")]
    {
        let raw = std::env::var_os("APPIMAGE")?;
        installable_appimage_for(Path::new(&raw))
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        None
    }
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn installable_appimage_for(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() || !path.is_file() {
        return None;
    }
    let parent = path.parent()?;
    if !dir_is_writable(parent) {
        return None;
    }
    Some(path.to_path_buf())
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn installable_app_bundle_for(exe: &Path) -> Option<PathBuf> {
    let macos_dir = exe.parent()?;
    if macos_dir.file_name().and_then(|n| n.to_str()) != Some("MacOS") {
        return None;
    }
    let contents_dir = macos_dir.parent()?;
    if contents_dir.file_name().and_then(|n| n.to_str()) != Some("Contents") {
        return None;
    }
    let app_bundle = contents_dir.parent()?;
    if app_bundle.extension().and_then(|e| e.to_str()) != Some("app") {
        return None;
    }
    let parent = app_bundle.parent()?;
    if !dir_is_writable(parent) {
        return None;
    }
    Some(app_bundle.to_path_buf())
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn dir_is_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".anclav-write-probe-{}", std::process::id()));
    match fs::OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// How long the update helper waits for this app to end its exit work, in
/// tenths of a second (5 min). The swap and relaunch wait for the app to be
/// gone: past this, while it still runs, the update is given up (offered again
/// later), so two copies never run side by side.
pub(crate) const RELAUNCH_WAIT_TICKS: u32 = 3000;

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) const MACOS_RELAUNCH_SCRIPT: &str = concat!(
    "pid=\"$1\"; target=\"$2\"; next=\"$3\"; staged_dir=\"$4\"; ticks=\"$5\"; prev=\"${target}.prev\"; ",
    "i=0; while kill -0 \"$pid\" 2>/dev/null; do ",
    "  if [ \"$i\" -ge \"$ticks\" ]; then rm -rf \"$next\"; exit 0; fi; ",
    "  sleep 0.1; i=$((i+1)); ",
    "done; ",
    "rm -rf \"$prev\"; ",
    "if mv \"$target\" \"$prev\"; then ",
    "  if mv \"$next\" \"$target\"; then ",
    "    /usr/bin/xattr -dr com.apple.quarantine \"$target\" 2>/dev/null || true; ",
    "    rm -rf \"$prev\"; ",
    "    [ -n \"$staged_dir\" ] && rm -rf \"$staged_dir\"; ",
    "    /usr/bin/open -n \"$target\"; ",
    "  else ",
    "    mv \"$prev\" \"$target\" 2>/dev/null || true; ",
    "    rm -rf \"$next\"; ",
    "  fi; ",
    "else ",
    "  rm -rf \"$next\"; ",
    "fi"
);

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) const LINUX_RELAUNCH_SCRIPT: &str = concat!(
    "pid=\"$1\"; target=\"$2\"; next=\"$3\"; staged_dir=\"$4\"; ticks=\"$5\"; prev=\"${target}.prev\"; ",
    "i=0; while kill -0 \"$pid\" 2>/dev/null; do ",
    "  if [ \"$i\" -ge \"$ticks\" ]; then rm -f \"$next\"; exit 0; fi; ",
    "  sleep 0.1; i=$((i+1)); ",
    "done; ",
    "rm -f \"$prev\"; ",
    "if mv \"$target\" \"$prev\" && mv \"$next\" \"$target\"; then ",
    "  rm -f \"$prev\"; ",
    "  [ -n \"$staged_dir\" ] && rm -rf \"$staged_dir\"; ",
    "  cd \"${OWD:-${HOME:-/}}\" 2>/dev/null || cd /; ",
    "  unset APPDIR APPIMAGE ARGV0 OWD LD_LIBRARY_PATH XDG_DATA_DIRS GSETTINGS_SCHEMA_DIR WEBKIT_EXEC_PATH WEBKIT_INJECTED_BUNDLE_PATH GIO_MODULE_DIR GDK_PIXBUF_MODULE_FILE GDK_PIXBUF_MODULEDIR GST_PLUGIN_SYSTEM_PATH; ",
    "  \"$target\" </dev/null >/dev/null 2>&1 & ",
    "else [ -e \"$prev\" ] && mv \"$prev\" \"$target\" 2>/dev/null || true; rm -f \"$next\"; fi"
);

/// Removes stale version directories in `cache/app-update/staged/` before
/// staging a new update into `stage_dir`.
pub(crate) fn prune_staged_siblings(stage_dir: &Path) {
    let Some(parent) = stage_dir.parent() else {
        return;
    };
    let Ok(entries) = fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path == stage_dir {
            continue;
        }
        if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_dir()) {
            let _ = fs::remove_dir_all(&path);
        } else {
            let _ = fs::remove_file(&path);
        }
    }
}

/// Extracts a verified `.app.tar.gz` into `stage_dir` and validates the
/// resulting `anclav.app` binaries, code signature, and VMM hypervisor
/// entitlement before allowing installation.
#[cfg(not(target_os = "macos"))]
pub fn stage_and_verify_app_bundle(archive: &Path, stage_dir: &Path) -> CommandResult<PathBuf> {
    use std::io::Read as _;
    use std::os::unix::fs::PermissionsExt;

    prune_staged_siblings(stage_dir);
    let _ = fs::remove_dir_all(stage_dir);
    fs::create_dir_all(stage_dir)?;
    let mut header = [0u8; 4];
    let ok = fs::File::open(archive)
        .and_then(|mut f| f.read_exact(&mut header))
        .is_ok()
        && &header == b"\x7fELF";
    if !ok {
        return Err(CommandError::new(Code::AppUpdate)
            .with("why", "malformed")
            .detail("staged AppImage is not a valid ELF executable"));
    }
    let staged = stage_dir.join("anclav.AppImage");
    fs::copy(archive, &staged)?;
    fs::set_permissions(&staged, fs::Permissions::from_mode(0o755))?;
    Ok(staged)
}

#[cfg(target_os = "macos")]
pub fn stage_and_verify_app_bundle(archive: &Path, stage_dir: &Path) -> CommandResult<PathBuf> {
    prune_staged_siblings(stage_dir);
    let _ = fs::remove_dir_all(stage_dir);
    fs::create_dir_all(stage_dir)?;
    let status = Command::new("/usr/bin/tar")
        .args(["-xzf"])
        .arg(archive)
        .arg("-C")
        .arg(stage_dir)
        .status()?;
    if !status.success() {
        return Err(CommandError::new(Code::AppUpdate)
            .with("why", "malformed")
            .detail("failed to unpack app update archive"));
    }
    let app = stage_dir.join("anclav.app");
    let meta = fs::symlink_metadata(&app).map_err(|_| {
        CommandError::new(Code::AppUpdate)
            .with("why", "malformed")
            .detail("archive did not contain anclav.app")
    })?;
    if !meta.file_type().is_dir() {
        return Err(CommandError::new(Code::AppUpdate)
            .with("why", "malformed")
            .detail("anclav.app in archive is not a directory"));
    }
    for rel in [
        "Contents/MacOS/anclav-desktop",
        "Contents/MacOS/anclav",
        "Contents/MacOS/anclav-vmm",
    ] {
        if !app.join(rel).is_file() {
            return Err(CommandError::new(Code::AppUpdate)
                .with("why", "malformed")
                .detail(format!("staged app missing {rel}")));
        }
    }
    #[cfg(target_os = "macos")]
    verify_macos_bundle_signature(&app)?;
    Ok(app)
}

#[cfg(target_os = "macos")]
fn verify_macos_bundle_signature(app: &Path) -> CommandResult<()> {
    let verify = Command::new("/usr/bin/codesign")
        .args(["--verify", "--deep", "--strict"])
        .arg(app)
        .status()?;
    if !verify.success() {
        return Err(CommandError::new(Code::AppUpdate)
            .with("why", "malformed")
            .detail("codesign verification failed for staged anclav.app"));
    }
    let ent = Command::new("/usr/bin/codesign")
        .args(["-d", "--entitlements", "-", "--xml"])
        .arg(app.join("Contents/MacOS/anclav-vmm"))
        .output()?;
    if !String::from_utf8_lossy(&ent.stdout).contains("com.apple.security.hypervisor") {
        return Err(CommandError::new(Code::AppUpdate)
            .with("why", "malformed")
            .detail("staged anclav-vmm missing hypervisor entitlement"));
    }
    Ok(())
}

/// Copies `staged_app` onto the same filesystem as `current_app` and spawns a
/// detached helper that waits for this process to exit (see
/// [`RELAUNCH_WAIT_TICKS`]), atomically swaps the bundle, clears any
/// quarantine xattr, and reopens `current_app`.
#[cfg(target_os = "macos")]
pub fn spawn_replace_and_relaunch(current_app: &Path, staged_app: &Path) -> CommandResult<()> {
    use std::os::unix::process::CommandExt;

    let parent = current_app.parent().ok_or_else(|| {
        CommandError::new(Code::AppUpdate)
            .with("why", "malformed")
            .detail("current app has no parent directory")
    })?;
    let sibling = parent.join(format!(".anclav-update-{}.app", std::process::id()));
    let _ = fs::remove_dir_all(&sibling);
    let copy = Command::new("/usr/bin/ditto")
        .arg(staged_app)
        .arg(&sibling)
        .status()?;
    if !copy.success() {
        let _ = fs::remove_dir_all(&sibling);
        return Err(CommandError::failed("failed to stage update next to anclav.app"));
    }
    let staged_dir = staged_app.parent().unwrap_or_else(|| Path::new(""));
    Command::new("/bin/sh")
        .args(["-c", MACOS_RELAUNCH_SCRIPT, "--"])
        .arg(std::process::id().to_string())
        .arg(current_app)
        .arg(&sibling)
        .arg(staged_dir)
        .arg(RELAUNCH_WAIT_TICKS.to_string())
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}

#[cfg(target_os = "linux")]
pub fn spawn_replace_and_relaunch(current_app: &Path, staged_app: &Path) -> CommandResult<()> {
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::process::CommandExt;

    let parent = current_app.parent().ok_or_else(|| {
        CommandError::new(Code::AppUpdate)
            .with("why", "malformed")
            .detail("current AppImage has no parent directory")
    })?;
    let sibling = parent.join(format!(".anclav-update-{}.AppImage", std::process::id()));
    let _ = fs::remove_file(&sibling);
    fs::copy(staged_app, &sibling)?;
    fs::set_permissions(&sibling, fs::Permissions::from_mode(0o755))?;
    let staged_dir = staged_app.parent().unwrap_or_else(|| Path::new(""));
    anclav_host_program::for_the_person("/bin/sh")
        .current_dir(parent)
        .args(["-c", LINUX_RELAUNCH_SCRIPT, "--"])
        .arg(std::process::id().to_string())
        .arg(current_app)
        .arg(&sibling)
        .arg(staged_dir)
        .arg(RELAUNCH_WAIT_TICKS.to_string())
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub fn spawn_replace_and_relaunch(_current_app: &Path, _staged_app: &Path) -> CommandResult<()> {
    Err(CommandError::failed(
        "in-app update installation is not supported on this platform",
    ))
}

#[cfg(test)]
#[path = "app_update_install_tests.rs"]
mod tests;
