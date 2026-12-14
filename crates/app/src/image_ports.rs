//! The guest images: the one every boot runs, and the ones kept from before.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use crate::ports::PortResult;

/// The guest image every new disk starts from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseImage {
    pub id: String,
    pub rootfs: PathBuf,
    pub kernel: PathBuf,
    pub initrd: PathBuf,
    pub kernel_release: String,
    pub base_fs_uuid: String,
    /// What Anclav runs in the machine: its agent, units and the kernel's
    /// modules, attached read-only on every boot (ADR 0012). Images imported
    /// before it existed have none.
    pub system_layer: Option<PathBuf>,
    /// The browser's shared, read-only layer, when the image has one (ADR 0009).
    pub browser_layer: Option<PathBuf>,
    /// The guest protocol its agent speaks; none from images made before.
    pub guest_protocol: Option<u32>,
}

impl BaseImage {
    /// Whether this app's machines can run on it: it has a system layer whose
    /// agent speaks `guest_protocol`, the one the runtime speaks.
    pub fn fits(&self, guest_protocol: u32) -> bool {
        self.system_layer.is_some() && self.guest_protocol == Some(guest_protocol)
    }
}

/// An image kept in the data directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredImage {
    pub id: String,
    /// Where its files are: a running machine's kernel inside it boots from it.
    pub folder: PathBuf,
    /// What its files take on the disk (blocks, not their apparent size).
    pub bytes: u64,
}

/// Installed local Camoufox override ISO disk and its verified identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserOverride {
    pub tag: String,
    pub sha256: String,
    pub disk: PathBuf,
}

pub trait ImageCatalog {
    /// The image new disks are made from; `None` before one is imported.
    fn current(&self) -> PortResult<Option<BaseImage>>;
    fn get(&self, id: &str) -> PortResult<BaseImage>;
    /// Recorded Camoufox browser tag in the current image's manifest, if any.
    fn current_browser_version(&self) -> PortResult<Option<String>> {
        Ok(None)
    }
    /// Installed local Camoufox override (tag, SHA-256, and ISO path), if any.
    fn browser_override(&self) -> PortResult<Option<BrowserOverride>> {
        Ok(None)
    }
    /// Installed local Camoufox override tag, if any.
    fn browser_override_tag(&self) -> PortResult<Option<String>> {
        Ok(self.browser_override()?.map(|o| o.tag))
    }
    /// Path to the read-only Camoufox override ISO disk, if installed.
    fn browser_override_disk(&self) -> PortResult<Option<PathBuf>> {
        Ok(self.browser_override()?.map(|o| o.disk))
    }
}

/// The images kept in the data directory, current or not.
pub trait KeptImages {
    /// Every image kept, with what its files take on the disk.
    fn stored(&self) -> PortResult<Vec<StoredImage>>;
    /// Removes an image; the current one is never removed.
    fn remove(&self, id: &str) -> PortResult<()>;
}

/// Takes a complete image folder in and makes it current, as `anclav
/// image-import` does; returns its id.
pub trait ImageImport {
    /// Imports `dir` only when its `manifest.json` names `expected_id` and
    /// speaks `expected_protocol`; otherwise refuses with
    /// [`ReleaseRefusal::Untrusted`] before touching stored images or `current`.
    fn import_checked(&self, dir: &Path, expected_id: &str, expected_protocol: u32) -> PortResult<String>;
}

/// A published image this app can run (ADR 0027).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageOffer {
    pub image: String,
    pub guest_protocol: u32,
    /// What downloading all of it takes.
    pub bytes: u64,
}

/// Where a download is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageStep {
    /// Bytes arriving: `done` of `total` for the whole image.
    Download,
    /// A whole file checked against its signed checksum, and unpacked.
    Check,
    /// The checked files taken in as the current image.
    Import,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageProgress {
    pub step: ImageStep,
    pub done: u64,
    pub total: u64,
}

/// Why no published image could be had, as the page tells it apart. The
/// release adapter reports these; [`crate::AppError::Release`] carries them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ReleaseRefusal {
    /// No address set, no key built in, or nothing published there yet.
    #[error("no guest image is published yet: build it (image/builder) and import it")]
    NotPublished,
    /// The published image is for another version of anclav.
    #[error("the published guest image is for another version of anclav")]
    OtherVersion,
    /// It failed a check: signature, pinned hash, its form, a file's checksum.
    #[error("the published guest image failed its check and was not used")]
    Untrusted,
    /// The volume has no room for the image (bytes needed and free).
    #[error("not enough free disk space for the guest image: {} MB needed, {} MB free", .need / 1_000_000, .free / 1_000_000)]
    NoSpace { need: u64, free: u64 },
    #[error("the download was cancelled")]
    Cancelled,
}

/// The images published for Anclav, fetched from this computer.
pub trait ImageReleases {
    /// The newest published image an app speaking `guest_protocol` can run.
    fn offer(&self, guest_protocol: u32) -> PortResult<ImageOffer>;
    /// Its files, complete and checked, in a folder [`ImageImport`] takes.
    /// What arrived before a cancel or a failure stays for the next try.
    fn download(
        &self,
        offer: &ImageOffer,
        progress: &mut dyn FnMut(ImageProgress),
        cancel: &AtomicBool,
    ) -> PortResult<PathBuf>;
    /// Removes the downloaded files (once imported).
    fn clear(&self) -> PortResult<()>;
}
