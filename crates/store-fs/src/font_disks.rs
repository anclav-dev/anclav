//! The person's fonts for a Windows or macOS persona (ADR 0013): the font files
//! of the folders they give (this computer's own when it is a Mac) that hold a
//! family the system shows, as a read-only ISO 9660 disk in the data folder
//! (`fonts/<system>.iso`), with the families it holds beside it
//! (`<system>.json`). Made once, on the person's request; every profile that
//! claims the system starts with it. Nothing is shipped or fetched.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anclav_app::FontDisk;
use anclav_domain::{FontSystem, font_families};
use serde::{Deserialize, Serialize};

use crate::iso::{self, IsoDate, IsoFile};
use crate::json;
use crate::layout::Layout;

type Result<T> = std::result::Result<T, anclav_app::AdapterError>;

/// The folders of this computer's own fonts, when it is a Mac: the system's
/// and those installed for every account.
pub const MAC_FONT_FOLDERS: [&str; 2] = ["/System/Library/Fonts", "/Library/Fonts"];

/// What a font file is named by; others are not read.
const FONT_EXTENSIONS: [&str; 3] = ["ttf", "otf", "ttc"];
/// Past these a folder is not searched further: files looked at, folders deep.
const FILES_MAX: usize = 20_000;
const DEPTH_MAX: usize = 8;
/// A font file larger than this is not one (the largest system ones are ~100 MB).
const FILE_MAX: u64 = 512 << 20;
/// What one read of a font's tables may ask for.
const READ_MAX: usize = 1 << 20;

#[derive(Debug, Serialize, Deserialize)]
struct Record {
    families: Vec<String>,
    files: usize,
    bytes: u64,
}

fn paths(layout: &Layout, system: FontSystem) -> (PathBuf, PathBuf) {
    let dir = layout.fonts();
    (
        dir.join(format!("{}.iso", system.name())),
        dir.join(format!("{}.json", system.name())),
    )
}

pub(crate) fn fonts(layout: &Layout, system: FontSystem) -> Result<Option<FontDisk>> {
    let (disk, record) = paths(layout, system);
    let Some(r) = json::read::<Record>(&record)? else {
        return Ok(None);
    };
    Ok(disk.exists().then_some(FontDisk {
        path: disk,
        families: r.families,
    }))
}

pub(crate) fn take(
    layout: &Layout,
    system: FontSystem,
    from: &[PathBuf],
    keep: &dyn Fn(&str) -> bool,
) -> Result<Option<FontDisk>> {
    let mut found = Vec::new();
    for dir in from {
        font_files(dir, 0, &mut found)?;
    }
    found.sort();
    let mut kept: Vec<(PathBuf, u64)> = Vec::new();
    let mut families: Vec<String> = Vec::new();
    for (path, len) in found {
        // The same file in two folders is taken once.
        if kept
            .iter()
            .any(|(p, l)| *l == len && p.file_name() == path.file_name())
        {
            continue;
        }
        let Some(names) = file_families(&path) else {
            continue;
        };
        let wanted: Vec<String> = names.into_iter().filter(|n| keep(n)).collect();
        if wanted.is_empty() {
            continue;
        }
        families.extend(wanted);
        kept.push((path, len));
    }
    if kept.is_empty() {
        return Ok(None);
    }
    families.sort();
    families.dedup();
    let files: Vec<IsoFile> = kept
        .iter()
        .enumerate()
        .map(|(i, (path, len))| IsoFile::numbered(i + 1, path.clone(), *len))
        .collect();
    let (disk, record) = paths(layout, system);
    fs::create_dir_all(layout.fonts())?;
    let making = disk.with_extension("iso.making");
    // Dated now: fontconfig rescans the folder of a new disk (it caches a
    // folder by its time).
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let bytes = iso::write(&making, &files, IsoDate::at(now)).inspect_err(|_| {
        let _ = fs::remove_file(&making);
    })?;
    fs::rename(&making, &disk)?;
    // Best effort: the fonts are the computer's own, or the person's copy.
    let _ = crate::backup::exclude(&disk);
    json::write(
        &record,
        &Record {
            families: families.clone(),
            files: files.len(),
            bytes,
        },
    )?;
    Ok(Some(FontDisk { path: disk, families }))
}

/// The font files under `dir`, with their sizes: links and hidden entries are
/// not followed, and past [`FILES_MAX`] or [`DEPTH_MAX`] nothing more is read.
fn font_files(dir: &Path, depth: usize, out: &mut Vec<(PathBuf, u64)>) -> Result<()> {
    if depth > DEPTH_MAX {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        if out.len() >= FILES_MAX {
            return Ok(());
        }
        let entry = entry?;
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let meta = entry.metadata()?;
        let path = entry.path();
        if meta.is_dir() {
            font_files(&path, depth + 1, out)?;
        } else if meta.is_file()
            && meta.len() <= FILE_MAX
            && path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| FONT_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        {
            out.push((path, meta.len()));
        }
    }
    Ok(())
}

/// The families a font file holds; `None` when it cannot be read as a font.
fn file_families(path: &Path) -> Option<Vec<String>> {
    let mut file = File::open(path).ok()?;
    font_families(&mut |at, len| {
        if len > READ_MAX {
            return None;
        }
        let mut buf = vec![0; len];
        file.seek(SeekFrom::Start(at)).ok()?;
        file.read_exact(&mut buf).ok()?;
        Some(buf)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A font file naming one family, as the domain's tests make it.
    fn font(family: &str) -> Vec<u8> {
        let utf16: Vec<u8> = family.encode_utf16().flat_map(u16::to_be_bytes).collect();
        let mut name = vec![0, 0, 0, 1, 0, 18];
        for v in [3u16, 1, 0x409, 1, u16::try_from(utf16.len()).unwrap(), 0] {
            name.extend(v.to_be_bytes());
        }
        name.extend(&utf16);
        let mut f = vec![0, 1, 0, 0, 0, 1, 0, 16, 0, 0, 0, 0];
        f.extend(b"name");
        f.extend([0; 4]);
        f.extend(28u32.to_be_bytes());
        f.extend(u32::try_from(name.len()).unwrap().to_be_bytes());
        f.extend(name);
        f
    }

    #[test]
    fn only_files_of_the_system_are_taken_once_and_found_again() {
        let home = tempfile::tempdir().unwrap();
        let from = tempfile::tempdir().unwrap();
        let sub = from.path().join("Supplemental");
        fs::create_dir_all(&sub).unwrap();
        fs::write(from.path().join("segoeui.ttf"), font("Segoe UI")).unwrap();
        fs::write(sub.join("tahoma.TTF"), font("Tahoma")).unwrap();
        fs::write(sub.join("other.ttf"), font("Not Windows")).unwrap();
        fs::write(sub.join("notes.txt"), b"x").unwrap();
        fs::write(sub.join("broken.ttf"), b"nope").unwrap();
        let layout = Layout::new(home.path());
        let keep = |f: &str| ["Segoe UI", "Tahoma"].contains(&f);
        assert_eq!(fonts(&layout, FontSystem::Windows).unwrap(), None);
        let disk = take(&layout, FontSystem::Windows, &[from.path().to_owned()], &keep)
            .unwrap()
            .unwrap();
        assert_eq!(disk.families, ["Segoe UI", "Tahoma"]);
        assert!(disk.path.ends_with("fonts/windows.iso"));
        assert_eq!(fonts(&layout, FontSystem::Windows).unwrap(), Some(disk));
        assert_eq!(fonts(&layout, FontSystem::MacOs).unwrap(), None);
        // A folder with nothing of the system changes nothing.
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(
            take(&layout, FontSystem::Windows, &[empty.path().to_owned()], &keep).unwrap(),
            None
        );
        assert!(fonts(&layout, FontSystem::Windows).unwrap().is_some());
    }
}
