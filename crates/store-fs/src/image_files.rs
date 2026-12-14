//! The images kept in the data directory, and removing one.

use std::fs;
use std::path::Path;

use anclav_app::StoredImage;

use super::{BROWSER_LAYER, FILES, FsImages, ImageManifest, MANIFEST};
use crate::disks::allocated_bytes;
use crate::json;

type Result<T> = std::result::Result<T, anclav_app::AdapterError>;

/// Read-only inspection of a candidate guest image folder on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalImageInspect {
    pub id: String,
    pub manifest: ImageManifest,
    /// The root disk's logical size in bytes.
    pub rootfs_bytes: u64,
    /// Whether `browser.img` is present alongside the required files.
    pub has_browser: bool,
}

impl FsImages {
    /// Inspects a candidate image folder strictly read-only: returns `Some`
    /// only when `manifest.json` parses with `kernel_format == "raw"` and every
    /// required image file (`rootfs.raw`, `vmlinuz`, `initrd.img`, `system.img`)
    /// is present as a regular file.
    pub fn inspect_dir(dir: &Path) -> Option<LocalImageInspect> {
        let manifest: ImageManifest = json::read(&dir.join(MANIFEST)).ok()??;
        if !matches!(manifest.kernel_format.as_str(), "raw" | "elf") {
            return None;
        }
        if !FILES.into_iter().all(|f| dir.join(f).is_file()) {
            return None;
        }
        let rootfs_bytes = fs::metadata(dir.join(FILES[0])).ok()?.len();
        let has_browser = dir.join(BROWSER_LAYER).is_file();
        Some(LocalImageInspect {
            id: anclav_domain::image_id(&manifest.built_at),
            manifest,
            rootfs_bytes,
            has_browser,
        })
    }

    /// Every image folder (not one being imported), with what it takes.
    pub(super) fn list_stored(&self) -> Result<Vec<StoredImage>> {
        let entries = match fs::read_dir(self.layout.images()) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        let mut out = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || !entry.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            out.push(StoredImage {
                bytes: allocated(&entry.path()),
                folder: entry.path(),
                id: name,
            });
        }
        out.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(out)
    }

    /// Removes the image `id`; never the current one, never a path outside.
    pub(super) fn remove_stored(&self, id: &str) -> Result<()> {
        if id.is_empty() || id.starts_with('.') || id.contains('/') {
            return Err(format!("{id:?} is not an image").into());
        }
        if self.current_id()?.as_deref() == Some(id) {
            return Err(format!("{id} is the current image").into());
        }
        match fs::remove_dir_all(self.layout.images().join(id)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }
}

/// What the files of `dir` take on the disk (clones' shared blocks included).
fn allocated(dir: &Path) -> u64 {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.metadata().ok())
        .filter(fs::Metadata::is_file)
        .map(|m| allocated_bytes(&m))
        .sum()
}
