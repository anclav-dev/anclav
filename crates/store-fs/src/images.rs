//! Guest images: imported from a build directory, one of them current.

use std::fs;
use std::path::Path;

use anclav_app::{
    BaseImage, BrowserOverride, ImageCatalog, ImageImport, KeptImages, ReleaseRefusal, StoredImage,
};
use anclav_domain::{IMAGE_BROWSER_LAYER, IMAGE_FILES, IMAGE_MANIFEST, IMAGE_SYSTEM_LAYER};
use serde::{Deserialize, Serialize};

use crate::json;
use crate::layout::Layout;

type Result<T> = std::result::Result<T, anclav_app::AdapterError>;

pub(crate) const MANIFEST: &str = IMAGE_MANIFEST;
pub(crate) const CURRENT: &str = "current";
/// What an image is made of (the domain names them once); the browser's layer
/// is imported when the build has it: the machines of profiles with the
/// browser get it (ADR 0018).
const FILES: [&str; 4] = IMAGE_FILES;
const SYSTEM_LAYER: &str = IMAGE_SYSTEM_LAYER;
const BROWSER_LAYER: &str = IMAGE_BROWSER_LAYER;

/// Written by `image/builder/build-rootfs.sh`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageManifest {
    pub os: String,
    pub kernel_release: String,
    pub kernel_format: String,
    pub root_partition: u32,
    pub base_fs_uuid: String,
    pub base_part_uuid: String,
    pub built_at: String,
    pub packages: u32,
    /// The guest protocol the system layer's agent speaks; none in images built
    /// before they had one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guest_protocol: Option<u32>,
    /// Camoufox browser tag baked into `browser.img`, when recorded by the builder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub browser_version: Option<String>,
}

#[derive(Debug, Clone)]
pub struct FsImages {
    layout: Layout,
}

impl FsImages {
    pub fn new(layout: Layout) -> Self {
        Self { layout }
    }

    /// Copies a built image in (APFS clones on macOS, so it costs no space) and makes it
    /// current. Returns its id. A build without one of its parts is refused, so
    /// an image never lacks its system; the browser's layer comes when it is there.
    pub fn import(&self, build_dir: &Path) -> Result<String> {
        self.import_inner(build_dir, None)
    }

    /// As [`Self::import`], but checks that `manifest.json` names `expected_id`
    /// and speaks `expected_protocol` before touching `images/` or `current`;
    /// a mismatch is refused with [`ReleaseRefusal::Untrusted`].
    pub fn import_checked(
        &self,
        build_dir: &Path,
        expected_id: &str,
        expected_protocol: u32,
    ) -> Result<String> {
        self.import_inner(build_dir, Some((expected_id, expected_protocol)))
    }

    fn import_inner(&self, build_dir: &Path, expected: Option<(&str, u32)>) -> Result<String> {
        let manifest: ImageManifest = match json::read(&build_dir.join(MANIFEST)) {
            Ok(Some(m)) => m,
            Ok(None) | Err(_) if expected.is_some() => return Err(ReleaseRefusal::Untrusted.into()),
            Ok(None) => return Err("no manifest.json in the build directory".into()),
            Err(e) => return Err(e.into()),
        };
        let id = anclav_domain::image_id(&manifest.built_at);
        if let Some((expected_id, expected_protocol)) = expected
            && (id != expected_id || manifest.guest_protocol != Some(expected_protocol))
        {
            return Err(ReleaseRefusal::Untrusted.into());
        }
        if !matches!(manifest.kernel_format.as_str(), "raw" | "elf") {
            return Err(format!("unsupported kernel format {}", manifest.kernel_format).into());
        }
        let missing: Vec<&str> = FILES
            .into_iter()
            .filter(|f| !build_dir.join(f).is_file())
            .collect();
        if !missing.is_empty() {
            return Err(format!(
                "the build is not complete: {} missing (image/builder/run-builder.sh build, then browser)",
                missing.join(", ")
            )
            .into());
        }
        let dir = self.layout.images().join(&id);
        let tmp = self.layout.images().join(format!(".{id}.importing"));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp)?;
        for f in FILES {
            fs::copy(build_dir.join(f), tmp.join(f))?;
        }
        if build_dir.join(BROWSER_LAYER).is_file() {
            fs::copy(build_dir.join(BROWSER_LAYER), tmp.join(BROWSER_LAYER))?;
        }
        json::write(&tmp.join(MANIFEST), &manifest)?;
        let _ = fs::remove_dir_all(&dir);
        fs::rename(&tmp, &dir)?;
        fs::write(self.layout.images().join(CURRENT), &id)?;
        Ok(id)
    }
}

/// The current image as Settings shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageInfo {
    pub id: String,
    pub manifest: ImageManifest,
    /// The root disk's size as stored (it is sparse: less on disk).
    pub rootfs_bytes: u64,
    /// Whether `system.img` is present in the image directory.
    pub has_system_layer: bool,
    /// Whether `browser.img` is present in the image directory.
    pub has_browser_layer: bool,
}

impl ImageInfo {
    /// Whether machines speaking `guest_protocol` can boot from this image.
    #[must_use]
    pub fn fits(&self, guest_protocol: u32) -> bool {
        self.has_system_layer && self.manifest.guest_protocol == Some(guest_protocol)
    }
}

impl FsImages {
    fn current_id(&self) -> Result<Option<String>> {
        match fs::read_to_string(self.layout.images().join(CURRENT)) {
            Ok(id) => Ok(Some(id.trim().to_owned())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// The current image's manifest and size; `None` before one is imported.
    pub fn current_info(&self) -> Result<Option<ImageInfo>> {
        let Some(id) = self.current_id()? else {
            return Ok(None);
        };
        let dir = self.layout.images().join(&id);
        let manifest: ImageManifest = json::read(&dir.join(MANIFEST))?.ok_or("image manifest missing")?;
        let rootfs_bytes = fs::metadata(dir.join(FILES[0]))?.len();
        let has_system_layer = dir.join(SYSTEM_LAYER).exists();
        let has_browser_layer = dir.join(BROWSER_LAYER).exists();
        Ok(Some(ImageInfo {
            id,
            manifest,
            rootfs_bytes,
            has_system_layer,
            has_browser_layer,
        }))
    }
}

#[path = "image_files.rs"]
mod files;

pub use files::LocalImageInspect;

impl ImageCatalog for FsImages {
    fn current(&self) -> Result<Option<BaseImage>> {
        self.current_id()?.map(|id| self.get(&id)).transpose()
    }

    fn get(&self, id: &str) -> Result<BaseImage> {
        let id = id.to_owned();
        let dir = self.layout.images().join(&id);
        let m: ImageManifest = json::read(&dir.join(MANIFEST))?.ok_or("image manifest missing")?;
        Ok(BaseImage {
            id,
            rootfs: dir.join(FILES[0]),
            kernel: dir.join(FILES[1]),
            initrd: dir.join(FILES[2]),
            kernel_release: m.kernel_release,
            base_fs_uuid: m.base_fs_uuid,
            system_layer: Some(dir.join(SYSTEM_LAYER)).filter(|p| p.exists()),
            browser_layer: Some(dir.join(BROWSER_LAYER)).filter(|p| p.exists()),
            guest_protocol: m.guest_protocol,
        })
    }

    fn current_browser_version(&self) -> Result<Option<String>> {
        Ok(self.current_info()?.and_then(|i| i.manifest.browser_version))
    }

    fn browser_override(&self) -> Result<Option<BrowserOverride>> {
        Ok(
            crate::browser_override::installed(&self.layout)?.map(|s| BrowserOverride {
                tag: s.tag,
                sha256: s.sha256,
                disk: self
                    .layout
                    .browser_override()
                    .join(crate::browser_override::OVERRIDE_ISO_FILE),
            }),
        )
    }
}

impl ImageImport for FsImages {
    fn import_checked(&self, dir: &Path, expected_id: &str, expected_protocol: u32) -> Result<String> {
        FsImages::import_checked(self, dir, expected_id, expected_protocol)
    }
}

impl KeptImages for FsImages {
    fn stored(&self) -> Result<Vec<StoredImage>> {
        self.list_stored()
    }

    fn remove(&self, id: &str) -> Result<()> {
        self.remove_stored(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imported_image_becomes_current() {
        let build = tempfile::tempdir().unwrap();
        for f in FILES.into_iter().chain([BROWSER_LAYER]) {
            fs::write(build.path().join(f), f).unwrap();
        }
        let m = ImageManifest {
            os: "Debian".into(),
            kernel_release: "6.12.0".into(),
            kernel_format: "raw".into(),
            root_partition: 1,
            base_fs_uuid: "u1".into(),
            base_part_uuid: "u2".into(),
            built_at: "2026-12-08T09:41:19Z".into(),
            packages: 1,
            guest_protocol: Some(1),
            browser_version: Some("v159.0-beta.43".into()),
        };
        json::write(&build.path().join(MANIFEST), &m).unwrap();
        let home = tempfile::tempdir().unwrap();
        let images = FsImages::new(Layout::new(home.path()));
        assert_eq!(images.current().unwrap(), None, "none before an import");
        assert_eq!(images.current_info().unwrap(), None);
        fs::remove_file(build.path().join(SYSTEM_LAYER)).unwrap();
        let err = images.import(build.path()).unwrap_err().to_string();
        assert!(err.contains("system.img"), "{err}");
        assert_eq!(
            images.current().unwrap(),
            None,
            "an incomplete build is not imported"
        );
        fs::write(build.path().join(SYSTEM_LAYER), SYSTEM_LAYER).unwrap();
        fs::remove_file(build.path().join(BROWSER_LAYER)).unwrap();
        let bare = images.import(build.path()).unwrap();
        assert_eq!(
            images.current().unwrap().unwrap().browser_layer,
            None,
            "the browser is optional"
        );
        fs::remove_dir_all(images.layout.images().join(bare)).unwrap();
        fs::write(build.path().join(BROWSER_LAYER), BROWSER_LAYER).unwrap();
        let id = images.import(build.path()).unwrap();
        assert_eq!(id, "debian-13-20261208t094119z");
        let cur = images.current().unwrap().unwrap();
        assert_eq!(cur.kernel_release, "6.12.0");
        assert_eq!(fs::read_to_string(&cur.initrd).unwrap(), "initrd.img");
        assert!(cur.fits(1) && !cur.fits(2));
        assert_eq!(
            cur.browser_layer,
            Some(images.layout.images().join(&id).join(BROWSER_LAYER))
        );
        let info = images.current_info().unwrap().unwrap();
        assert_eq!(
            (info.id.as_str(), info.rootfs_bytes),
            (id.as_str(), "rootfs.raw".len() as u64)
        );
        assert!(info.fits(1) && !info.fits(2));
        assert!(info.has_browser_layer);
        assert_eq!(
            images.current_browser_version().unwrap().as_deref(),
            Some("v159.0-beta.43")
        );
    }

    #[test]
    fn the_current_image_and_paths_outside_are_never_removed() {
        let home = tempfile::tempdir().unwrap();
        let images = FsImages::new(Layout::new(home.path()));
        let root = images.layout.images();
        for id in ["old", "new", ".new.importing"] {
            fs::create_dir_all(root.join(id)).unwrap();
            fs::write(root.join(id).join("rootfs.raw"), vec![1u8; 10_000]).unwrap();
        }
        fs::write(root.join(CURRENT), "new").unwrap();
        let stored = images.stored().unwrap();
        let ids: Vec<&str> = stored.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, ["new", "old"], "an import under way is not an image yet");
        assert!(stored[1].bytes >= 10_000, "{stored:?}");
        assert_eq!(stored[1].folder, root.join("old"));
        assert!(images.remove("new").is_err());
        for bad in ["", "..", "../profiles", ".new.importing"] {
            assert!(images.remove(bad).is_err(), "{bad:?}");
        }
        images.remove("old").unwrap();
        assert!(!root.join("old").exists() && root.join("new").exists());
        images.remove("old").unwrap();
    }

    #[test]
    fn import_checked_refuses_mismatch_before_touching_stored_images_or_current() {
        let write_build = |dir: &Path, built_at: &str, protocol: Option<u32>, tag: &str| {
            for f in FILES {
                fs::write(dir.join(f), format!("{f}:{tag}")).unwrap();
            }
            let m = ImageManifest {
                os: "Debian".into(),
                kernel_release: "6.12.0".into(),
                kernel_format: "raw".into(),
                root_partition: 1,
                base_fs_uuid: "u1".into(),
                base_part_uuid: "u2".into(),
                built_at: built_at.into(),
                packages: 1,
                guest_protocol: protocol,
                browser_version: None,
            };
            json::write(&dir.join(MANIFEST), &m).unwrap();
        };
        let home = tempfile::tempdir().unwrap();
        let images = FsImages::new(Layout::new(home.path()));
        let existing_build = tempfile::tempdir().unwrap();
        write_build(existing_build.path(), "2026-12-08T09:41:19Z", Some(7), "orig");
        let existing_id = images.import(existing_build.path()).unwrap();

        // Mismatch: claims existing image's built_at while caller expects a newer id.
        let bad_id = tempfile::tempdir().unwrap();
        write_build(bad_id.path(), "2026-12-08T09:41:19Z", Some(7), "tampered");
        let err = images
            .import_checked(bad_id.path(), "debian-13-20261210t071538z", 7)
            .unwrap_err();
        assert_eq!(
            err.downcast_ref::<ReleaseRefusal>(),
            Some(&ReleaseRefusal::Untrusted)
        );

        // Mismatch: expected id matches, but guest_protocol disagrees (wrong or absent).
        for proto in [Some(8), None] {
            let bad_proto = tempfile::tempdir().unwrap();
            write_build(bad_proto.path(), "2026-12-10T07:15:38Z", proto, "wrong-proto");
            let err = images
                .import_checked(bad_proto.path(), "debian-13-20261210t071538z", 7)
                .unwrap_err();
            assert_eq!(
                err.downcast_ref::<ReleaseRefusal>(),
                Some(&ReleaseRefusal::Untrusted)
            );
        }

        // Neither current nor the existing image's files nor any new folder were touched.
        let cur = images.current().unwrap().unwrap();
        assert_eq!(cur.id, existing_id);
        assert_eq!(fs::read_to_string(&cur.kernel).unwrap(), "vmlinuz:orig");
        assert!(!images.layout.images().join("debian-13-20261210t071538z").exists());
    }
}
