//! The browser's shared layer (ADR 0009): the machine's third disk, read-only,
//! a squashfs, mounted once. And what a Windows or macOS persona reads its
//! fonts from (ADR 0013): the layer's groups that system reads and the disk of
//! the person's fonts, if attached, through a fontconfig file of its own;
//! a Linux persona the same way, with the layer's Linux groups and the
//! machine's own fonts.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use anclav_domain::{BrowserOs, FontSystem};
use anyhow::{Context, Result};

use crate::browser_outcome::NoLayer;
use crate::browser_override::probe_iso_volume_id;
use crate::browser_plan::{
    BrowserFonts, FONT_GROUPS_DIR, FONTCONFIG_DIR, FONTS_CONF, FONTS_CONF_SEEN, FONTS_DIR, ISO_DISKS,
    LAYER_DIR, LAYER_DISK, ROOT_DIR, SQUASHFS_MAGIC, font_groups, fonts_conf, is_fonts_volume_id,
};
use crate::browser_profile;
use crate::browser_view;
use crate::system::cmd_by;
use crate::work::Deadline;

/// Mounts the layer once: the machine's third disk, read-only, a squashfs. Its
/// tools end at `deadline`: a disk that hangs fails the start, never the agent.
pub fn mount_layer(deadline: &Deadline) -> Result<()> {
    if cmd_by(deadline, "mountpoint", &["-q", LAYER_DIR]).is_ok() {
        return Ok(());
    }
    for module in ["squashfs", "overlay"] {
        cmd_by(deadline, "modprobe", &[module])?;
    }
    let disk = layer_disk().ok_or(NoLayer)?;
    fs::create_dir_all(LAYER_DIR)?;
    fs::create_dir_all(ROOT_DIR)?;
    cmd_by(
        deadline,
        "mount",
        &["-t", "squashfs", "-o", "ro", disk, LAYER_DIR],
    )
    .map(drop)
}

/// Whether the read-only browser squashfs layer (`/dev/vdc`) is attached.
pub fn has_layer() -> bool {
    layer_disk().is_some()
}

fn layer_disk() -> Option<&'static str> {
    let mut magic = [0u8; 4];
    fs::File::open(LAYER_DISK)
        .and_then(|mut f| f.read_exact(&mut magic))
        .is_ok_and(|()| &magic == SQUASHFS_MAGIC)
        .then_some(LAYER_DISK)
}

/// At most `max` bytes of the file at `path` as the browser sees it: in the
/// user's `home` (never through a link: the user owns it, this runs as root),
/// or in its install folder (the update, `override_dir`, or the layer).
pub fn read_seen(home: &Path, override_dir: Option<&Path>, path: &str, max: u64) -> Option<Vec<u8>> {
    if let Ok(rel) = Path::new(path).strip_prefix(home) {
        return browser_profile::read_in_home(home, rel, max);
    }
    if !path.starts_with("/opt/browser/") {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(browser_path(override_dir, path))
        .ok()?
        .take(max)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(bytes)
}

/// Resolves a path under `/opt/browser` against `override_dir` first when an
/// extracted browser override is active, falling back to `LAYER_DIR`.
fn browser_path(override_dir: Option<&Path>, guest_path: &str) -> PathBuf {
    if let Some(dir) = override_dir
        && let Some(rel) = guest_path.strip_prefix("/opt/browser/")
    {
        let candidate = dir.join(rel);
        if candidate.exists() {
            return candidate;
        }
    }
    PathBuf::from(format!("{LAYER_DIR}{guest_path}"))
}

/// The persona's fonts: its system's fontconfig file written to the screen's
/// folder, reading the layer's groups that system reads. For Linux (`system`
/// `None`) also the machine's own fonts, as a Linux desktop has both; for
/// Windows or macOS, when `disk` (the machine started with the person's fonts
/// of that system), the disk of them, which the start script mounts in the
/// browser's namespace over the machine's fonts. Without the file Camoufox
/// reads only its top-level font, never the layer's groups.
pub fn fonts(
    system: Option<FontSystem>,
    disk: bool,
    override_dir: Option<&Path>,
    deadline: &Deadline,
) -> Result<BrowserFonts> {
    let os = system.map_or(BrowserOs::Linux, FontSystem::os);
    let groups = fs::read_to_string(browser_path(
        override_dir,
        &format!("{FONT_GROUPS_DIR}/groups.json"),
    ))
    .ok()
    .and_then(|g| font_groups(&g, os))
    .context("the browser's font groups")?;
    let mut dirs: Vec<String> = groups
        .iter()
        .map(|g| format!("{FONT_GROUPS_DIR}/{g}"))
        .filter(|d| fs::metadata(browser_path(override_dir, d)).is_ok_and(|m| m.is_dir()))
        .collect();
    if system.is_none() {
        dirs.push(FONTS_DIR.to_owned());
    }
    let disk = if system.is_some() && disk {
        cmd_by(deadline, "modprobe", &["isofs"])?;
        let found = font_disk().context("the fonts' disk is not attached")?;
        dirs.push(FONTS_DIR.to_owned());
        Some(found.to_owned())
    } else {
        None
    };
    let template = fs::read_to_string(browser_path(
        override_dir,
        &format!("{FONTCONFIG_DIR}/{}/fonts.conf", os.name()),
    ))
    .context("the browser's fontconfig")?;
    let conf = fonts_conf(&template, &dirs).context("the browser's fontconfig names no font folder")?;
    browser_view::write_view_path(Path::new(FONTS_CONF), conf.as_bytes(), 0o644)?;
    Ok(BrowserFonts {
        disk,
        conf: Some(FONTS_CONF_SEEN.to_owned()),
    })
}

/// The disk of the person's fonts: an ISO 9660 disk whose Volume ID is `"MEDIA0"`
/// (or legacy `"FONTS"`).
fn font_disk() -> Option<&'static str> {
    ISO_DISKS
        .into_iter()
        .find(|d| probe_iso_volume_id(Path::new(d)).as_deref().is_some_and(is_fonts_volume_id))
}
