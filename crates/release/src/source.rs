//! The app's port over the releases: where they are, how they are checked
//! and where their files wait until imported, with the refusals the page
//! tells apart typed (`ReleaseRefusal`).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use anclav_app::{AdapterError, ImageOffer, ImageProgress, ImageReleases, ReleaseRefusal};

use crate::error::ReleaseError;
use crate::fetch::Releases;
use crate::trust::BuiltIn;

/// The releases at one address, their files kept under `root` while they
/// arrive.
#[derive(Debug)]
pub struct ReleaseSource {
    releases: Releases,
    root: PathBuf,
}

impl ReleaseSource {
    /// The source at `url` (the person's setting) or else the built-in
    /// address, checked with the built-in key; `None` while either is missing.
    /// `proxy`: optional explicit override; otherwise uses the host proxy resolver.
    pub fn new(
        url: Option<&str>,
        proxy: Option<&str>,
        built_in: &BuiltIn,
        root: &Path,
    ) -> Result<Option<Self>, ReleaseError> {
        let url = url.map(str::trim).filter(|u| !u.is_empty()).or(built_in.url());
        let (Some(url), Some(trust)) = (url, built_in.trust()?) else {
            return Ok(None);
        };
        Ok(Some(Self {
            releases: Releases::new(url, proxy, trust)?,
            root: root.to_owned(),
        }))
    }
}

impl ImageReleases for ReleaseSource {
    fn offer(&self, guest_protocol: u32) -> Result<ImageOffer, AdapterError> {
        let r = self.releases.offer(guest_protocol).map_err(port_error)?;
        Ok(ImageOffer {
            bytes: r.bytes(),
            image: r.image,
            guest_protocol: r.guest_protocol,
        })
    }

    fn download(
        &self,
        offer: &ImageOffer,
        progress: &mut dyn FnMut(ImageProgress),
        cancel: &AtomicBool,
    ) -> Result<PathBuf, AdapterError> {
        let release = self.releases.release(&offer.image).map_err(port_error)?;
        if release.guest_protocol != offer.guest_protocol {
            return Err(ReleaseRefusal::Untrusted.into());
        }
        self.releases
            .download(&release, &self.root, progress, cancel)
            .map_err(port_error)
    }

    fn clear(&self) -> Result<(), AdapterError> {
        match fs::remove_dir_all(&self.root) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }
}

/// A refusal the page names, or the failure's own words.
fn port_error(e: ReleaseError) -> AdapterError {
    let refusal = match e {
        ReleaseError::NotPublished(_) => ReleaseRefusal::NotPublished,
        // Published runtime is behind this build's guest protocol: no matching
        // runtime is published yet (the app itself is NOT outdated).
        ReleaseError::OtherVersion { published, wanted } if published < wanted => {
            ReleaseRefusal::NotPublished
        }
        ReleaseError::OtherVersion { .. } => ReleaseRefusal::OtherVersion,
        ReleaseError::NoSpace { need, free } => ReleaseRefusal::NoSpace { need, free },
        ReleaseError::Cancelled => ReleaseRefusal::Cancelled,
        ReleaseError::BadSignature
        | ReleaseError::NotPinned
        | ReleaseError::Malformed(_)
        | ReleaseError::Damaged(_) => ReleaseRefusal::Untrusted,
        other => return other.into(),
    };
    refusal.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_version_maps_older_published_to_not_published_and_newer_to_other_version() {
        let older = port_error(ReleaseError::OtherVersion { published: 12, wanted: 13 });
        assert!(matches!(older.downcast_ref::<ReleaseRefusal>(), Some(ReleaseRefusal::NotPublished)));

        let newer = port_error(ReleaseError::OtherVersion { published: 14, wanted: 13 });
        assert!(matches!(newer.downcast_ref::<ReleaseRefusal>(), Some(ReleaseRefusal::OtherVersion)));
    }
}
