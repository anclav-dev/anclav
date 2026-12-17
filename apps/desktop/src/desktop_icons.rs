//! Linux: the icon a `.desktop` entry names (`Icon=`), looked up as the
//! freedesktop icon theme spec lays it out: an absolute path, or a name in the
//! `hicolor` theme (largest size first, then `scalable`) or in `pixmaps`, under
//! every data folder (`XDG_DATA_HOME`, `XDG_DATA_DIRS`, Flatpak's and Snap's
//! exports). Only a regular PNG or SVG file of at most 512 KiB is read; a name
//! with a path in it is refused.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};

const MAX_ICON_BYTES: u64 = 512 * 1024;
const MAX_ENTRY_BYTES: u64 = 64 * 1024;
const SIZES: [&str; 7] = [
    "256x256", "128x128", "96x96", "64x64", "48x48", "32x32", "scalable",
];
const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

type Cache = Mutex<HashMap<String, Option<String>>>;
static CACHE: OnceLock<Cache> = OnceLock::new();

/// The data folders of this computer, in the spec's order.
fn data_dirs() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let mut dirs =
        vec![std::env::var_os("XDG_DATA_HOME").map_or_else(|| home.join(".local/share"), PathBuf::from)];
    let system = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".to_owned());
    dirs.extend(
        system
            .split(':')
            .filter(|d| d.starts_with('/'))
            .map(PathBuf::from),
    );
    dirs.extend([
        home.join(".local/share/flatpak/exports/share"),
        PathBuf::from("/var/lib/flatpak/exports/share"),
        PathBuf::from("/var/lib/snapd/desktop"),
    ]);
    dirs
}

/// [`icon_in`] this computer's data folders, cached by the entries' names.
pub(super) fn cached(entries: &[&str]) -> Option<String> {
    let key = entries.join("\n");
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(found) = cache.lock().unwrap_or_else(PoisonError::into_inner).get(&key) {
        return found.clone();
    }
    let icon = icon_in(&data_dirs(), entries);
    cache
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(key, icon.clone());
    icon
}

/// The icon of the first of `entries` (names of `.desktop` files) found under
/// `dirs`, as a `data:` URL.
pub(super) fn icon_in(dirs: &[PathBuf], entries: &[&str]) -> Option<String> {
    entries.iter().find_map(|entry| {
        let name = dirs
            .iter()
            .find_map(|d| icon_name(&d.join("applications").join(format!("{entry}.desktop"))))?;
        resolve(dirs, &name)
    })
}

fn icon_name(entry: &Path) -> Option<String> {
    let meta = fs::metadata(entry).ok()?;
    if !meta.is_file() || meta.len() > MAX_ENTRY_BYTES {
        return None;
    }
    let text = fs::read_to_string(entry).ok()?;
    let value = text.lines().find_map(|l| l.trim().strip_prefix("Icon="))?.trim();
    (!value.is_empty() && !value.chars().any(char::is_control)).then(|| value.to_owned())
}

fn resolve(dirs: &[PathBuf], name: &str) -> Option<String> {
    if name.starts_with('/') {
        return read_icon(Path::new(name));
    }
    if name.contains('/') || name.starts_with('.') {
        return None;
    }
    let themed = dirs.iter().flat_map(|d| {
        SIZES.iter().flat_map(move |size| {
            ["png", "svg"].map(|ext| {
                d.join("icons/hicolor")
                    .join(size)
                    .join("apps")
                    .join(format!("{name}.{ext}"))
            })
        })
    });
    let pixmaps = dirs
        .iter()
        .flat_map(|d| ["png", "svg"].map(|ext| d.join("pixmaps").join(format!("{name}.{ext}"))));
    themed.chain(pixmaps).find_map(|p| read_icon(&p))
}

/// A regular PNG or SVG file (links followed: themes link their icons) as a `data:` URL.
fn read_icon(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_ICON_BYTES {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    let ext = path.extension()?.to_str()?;
    let mime = if ext.eq_ignore_ascii_case("png") && bytes.starts_with(PNG_SIGNATURE) {
        "image/png"
    } else if ext.eq_ignore_ascii_case("svg") && bytes.windows(4).any(|w| w == b"<svg") {
        "image/svg+xml"
    } else {
        return None;
    };
    Some(format!("data:{mime};base64,{}", crate::bridge::encode(&bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_a_desktop_entry_names_is_found_in_the_theme() {
        let tmp = tempfile::tempdir().unwrap();
        let (local, system) = (tmp.path().join("local"), tmp.path().join("system"));
        fs::create_dir_all(system.join("applications")).unwrap();
        fs::write(
            system.join("applications/google-chrome.desktop"),
            "[Desktop Entry]\nName=Google Chrome\nIcon=google-chrome\n",
        )
        .unwrap();
        let dirs = [local.clone(), system.clone()];
        assert_eq!(icon_in(&dirs, &["google-chrome"]), None, "no icon file yet");

        let big = system.join("icons/hicolor/256x256/apps");
        fs::create_dir_all(&big).unwrap();
        let mut png = PNG_SIGNATURE.to_vec();
        png.extend_from_slice(b"rest");
        fs::write(big.join("google-chrome.png"), &png).unwrap();
        let found = icon_in(&dirs, &["missing", "google-chrome"]).unwrap();
        assert!(found.starts_with("data:image/png;base64,"), "{found}");

        fs::create_dir_all(local.join("applications")).unwrap();
        let svg = tmp.path().join("own.svg");
        fs::write(&svg, "<svg xmlns='http://www.w3.org/2000/svg'/>").unwrap();
        fs::write(
            local.join("applications/google-chrome.desktop"),
            format!("Icon={}\n", svg.display()),
        )
        .unwrap();
        assert!(
            icon_in(&dirs, &["google-chrome"])
                .unwrap()
                .starts_with("data:image/svg+xml;base64,")
        );
    }

    #[test]
    fn names_with_a_path_and_files_that_are_not_icons_are_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        fs::create_dir_all(dir.join("pixmaps")).unwrap();
        fs::write(dir.join("pixmaps/fake.png"), "not a png").unwrap();
        assert_eq!(resolve(std::slice::from_ref(&dir), "fake"), None);
        assert_eq!(resolve(std::slice::from_ref(&dir), "../pixmaps/fake"), None);
        assert_eq!(read_icon(&dir.join("pixmaps/fake.png")), None);
    }
}
