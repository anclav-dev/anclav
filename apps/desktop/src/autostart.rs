//! Launching `anclav` automatically when the person signs in to this computer:
//! a user `LaunchAgent` plist on macOS (`~/Library/LaunchAgents/app.anclav.desktop.plist`)
//! and an XDG autostart desktop entry on Linux (`$XDG_CONFIG_HOME/autostart/anclav.desktop`).

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anclav_store_fs::Layout;
use tauri::AppHandle;

use crate::error::{CommandError, CommandResult};
use crate::off_main;
use crate::settings::AppSettingsView;

#[cfg(any(target_os = "macos", test))]
const LAUNCH_AGENT_LABEL: &str = "app.anclav.desktop";
#[cfg(any(target_os = "macos", test))]
const LAUNCH_AGENT_FILE: &str = "app.anclav.desktop.plist";
#[cfg(any(target_os = "macos", test))]
const MACOS_SUBDIRS: [&str; 2] = ["Library", "LaunchAgents"];
#[cfg(any(target_os = "linux", test))]
const DESKTOP_ENTRY_FILE: &str = "anclav.desktop";
#[cfg(any(target_os = "linux", test))]
const LINUX_SUBDIRS: [&str; 1] = ["autostart"];

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Checks that `base` and every intermediate segment in `subdirs` is a real
/// directory (never a symlink), creating missing segments with `0o755`.
fn ensure_real_subdirs(base: &Path, subdirs: &[&str], create_base: bool) -> io::Result<PathBuf> {
    let mut cur = base.to_path_buf();
    check_real_dir(&cur, create_base)?;
    for seg in subdirs {
        cur.push(seg);
        check_real_dir(&cur, true)?;
    }
    Ok(cur)
}

/// Checks `base` and every intermediate segment in `subdirs` without creating
/// anything; returns `Ok(None)` if any segment does not exist, or an error if
/// any segment is a symlink or non-directory.
fn verify_existing_subdirs(base: &Path, subdirs: &[&str]) -> io::Result<Option<PathBuf>> {
    let mut cur = base.to_path_buf();
    if !existing_real_dir(&cur)? {
        return Ok(None);
    }
    for seg in subdirs {
        cur.push(seg);
        if !existing_real_dir(&cur)? {
            return Ok(None);
        }
    }
    Ok(Some(cur))
}

fn check_real_dir(dir: &Path, create_if_missing: bool) -> io::Result<()> {
    match fs::symlink_metadata(dir) {
        Ok(meta) if meta.file_type().is_symlink() => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("refusing to follow symlink directory: {}", dir.display()),
        )),
        Ok(meta) if meta.is_dir() => Ok(()),
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("expected a directory: {}", dir.display()),
        )),
        Err(e) if e.kind() == io::ErrorKind::NotFound && create_if_missing => {
            fs::create_dir(dir)?;
            fs::set_permissions(dir, fs::Permissions::from_mode(0o755))?;
            Ok(())
        }
        Err(e) => Err(e),
    }
}

fn existing_real_dir(dir: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(dir) {
        Ok(meta) if meta.file_type().is_symlink() => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("refusing to follow symlink directory: {}", dir.display()),
        )),
        Ok(meta) if meta.is_dir() => Ok(true),
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("expected a directory: {}", dir.display()),
        )),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// Refuses to overwrite or remove through a symlink target file.
fn reject_symlink_file(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("refusing to follow symlink file: {}", path.display()),
        )),
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Atomically writes `contents` to `target` (`0o644`) via a unique sibling temp file.
fn write_atomic(dir: &Path, name: &str, contents: &str) -> io::Result<()> {
    let target = dir.join(name);
    reject_symlink_file(&target)?;
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".{name}.tmp.{}.{seq}", std::process::id()));
    let write_res = (|| -> io::Result<()> {
        let mut file = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        file.set_permissions(fs::Permissions::from_mode(0o644))?;
        file.write_all(contents.as_bytes())?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    if let Err(err) = fs::rename(&tmp, &target) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

/// Removes `target` if present (ignoring `NotFound`, rejecting symlink files).
fn remove_entry(target: &Path) -> io::Result<()> {
    reject_symlink_file(target)?;
    match fs::remove_file(target) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

fn validated_exe_str(exe: &Path) -> io::Result<&str> {
    let exe_str = exe
        .to_str()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "executable path is not valid UTF-8"))?;
    if exe_str.is_empty() || exe_str.chars().any(char::is_control) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "executable path contains invalid control characters",
        ));
    }
    Ok(exe_str)
}

#[cfg(any(target_os = "macos", test))]
fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(any(target_os = "macos", test))]
fn render_plist(exe: &Path) -> io::Result<String> {
    let escaped = escape_xml(validated_exe_str(exe)?);
    Ok(format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
         \t<key>Label</key>\n\
         \t<string>{LAUNCH_AGENT_LABEL}</string>\n\
         \t<key>ProgramArguments</key>\n\
         \t<array>\n\
         \t\t<string>{escaped}</string>\n\
         \t</array>\n\
         \t<key>RunAtLoad</key>\n\
         \t<true/>\n\
         \t<key>KeepAlive</key>\n\
         \t<false/>\n\
         \t<key>ProcessType</key>\n\
         \t<string>Interactive</string>\n\
         </dict>\n\
         </plist>\n"
    ))
}

#[cfg(test)]
fn macos_plist_path(home: &Path) -> PathBuf {
    home.join("Library").join("LaunchAgents").join(LAUNCH_AGENT_FILE)
}

#[cfg(any(target_os = "macos", test))]
fn plist_is_disabled(text: &str) -> bool {
    let compact: String = text.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    compact.contains("<key>Disabled</key><true/>")
}

#[cfg(any(target_os = "macos", test))]
fn macos_is_enabled_in(home: &Path) -> bool {
    let Ok(Some(dir)) = verify_existing_subdirs(home, &MACOS_SUBDIRS) else {
        return false;
    };
    let path = dir.join(LAUNCH_AGENT_FILE);
    let Ok(meta) = fs::symlink_metadata(&path) else {
        return false;
    };
    meta.is_file() && fs::read_to_string(&path).is_ok_and(|text| !plist_is_disabled(&text))
}

#[cfg(any(target_os = "macos", test))]
fn macos_set_enabled_in(home: &Path, exe: &Path, on: bool) -> io::Result<()> {
    if on {
        let plist = render_plist(exe)?;
        let dir = ensure_real_subdirs(home, &MACOS_SUBDIRS, false)?;
        write_atomic(&dir, LAUNCH_AGENT_FILE, &plist)
    } else if let Some(dir) = verify_existing_subdirs(home, &MACOS_SUBDIRS)? {
        remove_entry(&dir.join(LAUNCH_AGENT_FILE))
    } else {
        Ok(())
    }
}

/// Quotes an executable path for an XDG Desktop Entry `Exec=` value:
/// Desktop Entry string unescaping runs first (`\\` -> `\`), then `Exec`
/// double-quoted argument unescaping (`\"`, `\$`, `` \` ``, `\\`) and field
/// codes (`%%`), so reserved characters require double-backslash escaping.
#[cfg(any(target_os = "linux", test))]
fn escape_desktop_exec(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 2);
    out.push('"');
    for ch in input.chars() {
        match ch {
            '\\' => out.push_str(r"\\\\"),
            '"' => out.push_str(r#"\\""#),
            '$' => out.push_str(r"\\$"),
            '`' => out.push_str(r"\\`"),
            '%' => out.push_str("%%"),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

#[cfg(any(target_os = "linux", test))]
fn render_desktop_entry(exe: &Path) -> io::Result<String> {
    let exec = escape_desktop_exec(validated_exe_str(exe)?);
    Ok(format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Version=1.0\n\
         Name=anclav\n\
         Comment=Isolated workspaces for AI coding agents\n\
         Exec={exec}\n\
         Terminal=false\n\
         X-GNOME-Autostart-enabled=true\n"
    ))
}

#[cfg(test)]
fn linux_desktop_path(config_dir: &Path) -> PathBuf {
    config_dir.join("autostart").join(DESKTOP_ENTRY_FILE)
}

#[cfg(any(target_os = "linux", test))]
fn linux_is_enabled_in(config_dir: &Path) -> bool {
    let Ok(Some(dir)) = verify_existing_subdirs(config_dir, &LINUX_SUBDIRS) else {
        return false;
    };
    let path = dir.join(DESKTOP_ENTRY_FILE);
    let Ok(meta) = fs::symlink_metadata(&path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    let Ok(text) = fs::read_to_string(&path) else {
        return false;
    };
    !text.lines().any(|line| {
        let trimmed = line.trim();
        trimmed == "Hidden=true" || trimmed == "X-GNOME-Autostart-enabled=false"
    })
}

#[cfg(any(target_os = "linux", test))]
fn linux_set_enabled_in(config_dir: &Path, exe: &Path, on: bool) -> io::Result<()> {
    if on {
        let entry = render_desktop_entry(exe)?;
        let dir = ensure_real_subdirs(config_dir, &LINUX_SUBDIRS, true)?;
        write_atomic(&dir, DESKTOP_ENTRY_FILE, &entry)
    } else if let Some(dir) = verify_existing_subdirs(config_dir, &LINUX_SUBDIRS)? {
        remove_entry(&dir.join(DESKTOP_ENTRY_FILE))
    } else {
        Ok(())
    }
}

#[cfg(target_os = "linux")]
fn linux_config_dir() -> io::Result<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        let p = PathBuf::from(xdg);
        if p.is_absolute() {
            return Ok(p);
        }
    }
    Ok(Layout::user_home()?.join(".config"))
}

fn current_executable() -> io::Result<PathBuf> {
    #[cfg(target_os = "linux")]
    if let Some(appimage) = std::env::var_os("APPIMAGE")
        && !appimage.is_empty()
    {
        let p = PathBuf::from(appimage);
        if p.is_absolute() && p.is_file() {
            return Ok(p);
        }
    }
    let exe = std::env::current_exe()?;
    Ok(exe.canonicalize().unwrap_or(exe))
}

/// Whether the OS is currently configured to launch `anclav` at login.
#[must_use]
pub fn is_enabled() -> bool {
    #[cfg(target_os = "macos")]
    {
        Layout::user_home().is_ok_and(|home| macos_is_enabled_in(&home))
    }
    #[cfg(target_os = "linux")]
    {
        linux_config_dir().is_ok_and(|cfg| linux_is_enabled_in(&cfg))
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        false
    }
}

/// Enables or disables launching `anclav` at login in the OS.
pub fn set_enabled(on: bool) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        let home = Layout::user_home()?;
        let exe = current_executable()?;
        macos_set_enabled_in(&home, &exe, on)
    }
    #[cfg(target_os = "linux")]
    {
        let cfg = linux_config_dir()?;
        let exe = current_executable()?;
        linux_set_enabled_in(&cfg, &exe, on)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = on;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "autostart is not supported on this platform",
        ))
    }
}

/// Settings → General → «Launch anclav at login».
#[tauri::command]
pub async fn set_launch_at_login(app: AppHandle, on: bool) -> CommandResult<AppSettingsView> {
    off_main::run(app, move |_, shared| {
        if on {
            shared.core.ensure_lasting_cli()?;
        }
        set_enabled(on).map_err(CommandError::failed)?;
        crate::settings::view(&shared.core)
    })
    .await
}

#[cfg(test)]
#[path = "autostart_tests.rs"]
mod tests;
