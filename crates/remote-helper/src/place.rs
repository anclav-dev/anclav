//! Putting an unpacked version in place, and taking the remote part off. The
//! app unpacked the version into `<data>/versions/<v>/` (checked by sha256)
//! and runs that version's helper: what it does here is idempotent, so an
//! install run twice leaves the same server.

use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::unit::{DIRECT_UNIT_FILE, LOCK_UNIT_FILE, UNIT_FILE, direct_unit_text, lock_unit_text, unit_text};

/// Left by an install that turned lingering on, so the uninstall turns it off
/// again (and leaves it alone when the person had it on before).
pub const LINGER_MARK: &str = "linger-by-app";
/// The file in a version's folder that names it.
pub const VERSION_FILE: &str = "VERSION";
/// What the app's files are kept in, besides the versions.
const KEPT: &[&str] = &["images", "components", "profiles"];
const PRIVATE: u32 = 0o700;

/// What the helper asks of the server's system.
pub trait System {
    fn daemon_reload(&self) -> Result<()>;
    fn lingering(&self) -> Result<bool>;
    fn enable_linger(&self) -> Result<()>;
    fn disable_linger(&self) -> Result<()>;
    /// The machines' units that run (or start or stop) now.
    fn running_machines(&self) -> Result<Vec<String>>;
    /// The versions (folder names under `versions`) some process runs from.
    fn versions_in_use(&self, versions: &Path) -> Result<Vec<String>>;
}

/// Where things are: the data folder and the user's systemd unit folder.
#[derive(Debug, Clone)]
pub struct Layout {
    pub data: PathBuf,
    pub units: PathBuf,
}

/// What an install did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Placed {
    pub version: String,
    pub unit_changed: bool,
    pub linger_turned_on: bool,
    pub removed: Vec<String>,
}

fn private_dir(path: &Path) -> Result<()> {
    fs::create_dir_all(path).with_context(|| format!("make {}", path.display()))?;
    fs::set_permissions(path, fs::Permissions::from_mode(PRIVATE))?;
    Ok(())
}

/// Writes `text` to `path` through a temporary file; false when it was so.
fn write_if_changed(path: &Path, text: &str) -> Result<bool> {
    if fs::read_to_string(path).is_ok_and(|old| old == text) {
        return Ok(false);
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("new");
    fs::write(&tmp, text)?;
    fs::rename(&tmp, path).with_context(|| format!("write {}", path.display()))?;
    Ok(true)
}

/// The version folder `version` is, checked to be one of `layout`'s.
fn version_of(layout: &Layout, version: &Path) -> Result<String> {
    let versions = layout.data.join("versions").canonicalize()?;
    let here = version.canonicalize()?;
    if here.parent() != Some(versions.as_path()) {
        bail!("{} is not a version in {}", here.display(), versions.display());
    }
    let name = here
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let named = fs::read_to_string(here.join(VERSION_FILE)).context("read the version's VERSION")?;
    if named.trim() != name {
        bail!("the folder {name} holds version {}", named.trim());
    }
    Ok(name)
}

pub fn install(layout: &Layout, version: &Path, sys: &impl System) -> Result<Placed> {
    let name = version_of(layout, version)?;
    private_dir(&layout.data)?;
    for kept in KEPT {
        private_dir(&layout.data.join(kept))?;
    }
    let mut placed = Placed {
        version: name.clone(),
        ..Placed::default()
    };
    let machine_changed = write_if_changed(&layout.units.join(UNIT_FILE), &unit_text(&layout.data))?;
    let direct_changed = write_if_changed(
        &layout.units.join(DIRECT_UNIT_FILE),
        &direct_unit_text(&layout.data),
    )?;
    let lock_changed = write_if_changed(&layout.units.join(LOCK_UNIT_FILE), &lock_unit_text(&layout.data))?;
    placed.unit_changed = machine_changed || direct_changed || lock_changed;
    if placed.unit_changed {
        sys.daemon_reload().context("reload the user's units")?;
    }
    if !sys.lingering()? {
        sys.enable_linger().context(
            "lingering is off and this user may not turn it on; as root run `loginctl enable-linger <user>`",
        )?;
        fs::write(layout.data.join(LINGER_MARK), "")?;
        placed.linger_turned_on = true;
    }
    let link = layout.data.join("current");
    let next = layout.data.join("current.new");
    let _ = fs::remove_file(&next);
    std::os::unix::fs::symlink(Path::new("versions").join(&name), &next)?;
    fs::rename(&next, &link).context("point current at the version")?;
    let versions = layout.data.join("versions");
    let in_use = sys.versions_in_use(&versions)?;
    for entry in fs::read_dir(&versions)? {
        let entry = entry?;
        let other = entry.file_name().to_string_lossy().into_owned();
        if other == name || in_use.contains(&other) {
            continue;
        }
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            fs::remove_dir_all(&path)?;
        } else {
            fs::remove_file(&path)?;
        }
        placed.removed.push(other);
    }
    placed.removed.sort();
    Ok(placed)
}

fn remove_any(path: &Path) -> Result<()> {
    let gone = match fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    };
    gone.with_context(|| format!("remove {}", path.display()))
}

/// Takes the remote part off; the profiles' folders stay (an empty one goes).
pub fn uninstall(layout: &Layout, sys: &impl System) -> Result<()> {
    let running = sys.running_machines()?;
    if !running.is_empty() {
        bail!("{} machine(s) still run here: stop them first", running.len());
    }
    let mut removed_unit = false;
    for file in [UNIT_FILE, DIRECT_UNIT_FILE, LOCK_UNIT_FILE] {
        let unit = layout.units.join(file);
        if unit.exists() {
            fs::remove_file(&unit)?;
            removed_unit = true;
        }
    }
    if removed_unit {
        sys.daemon_reload().context("reload the user's units")?;
    }
    for part in ["current", "current.new", "versions", "images", "components"] {
        remove_any(&layout.data.join(part))?;
    }
    let mark = layout.data.join(LINGER_MARK);
    if mark.exists() {
        sys.disable_linger().context("turn lingering off again")?;
        fs::remove_file(&mark)?;
    }
    // Only empty folders go: a profile's files are the person's to delete.
    let _ = fs::remove_dir(layout.data.join("profiles"));
    let _ = fs::remove_dir(&layout.data);
    Ok(())
}

#[cfg(test)]
#[path = "place_tests.rs"]
mod tests;
