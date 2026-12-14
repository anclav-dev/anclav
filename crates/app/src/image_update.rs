//! The guest image out of the box (ADR 0027): on the first run and when the
//! person checks for a newer one, the published image is offered, downloaded
//! from this computer (checked against its signed manifest) and imported the
//! way `anclav image-import` imports a built one; old images then go as after
//! any import (`ImageService`).

use std::sync::atomic::AtomicBool;

use crate::error::{AppError, StepExt};
use crate::image_ports::{
    ImageCatalog, ImageImport, ImageOffer, ImageProgress, ImageReleases, ImageStep, ReleaseRefusal,
};

/// An image installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageInstalled {
    pub id: String,
    /// Why the downloaded files could not be removed: the image is in, they
    /// are only taking room, and the caller says so in its log.
    pub leftover: Option<String>,
}

#[derive(Debug)]
pub struct ImageUpdate<'a, R, I> {
    /// `None`: nowhere to fetch from (no address, or no key built in).
    pub releases: Option<&'a R>,
    pub images: &'a I,
    /// The guest protocol this app's machines speak.
    pub guest_protocol: u32,
}

impl<R: ImageReleases, I: ImageCatalog + ImageImport> ImageUpdate<'_, R, I> {
    /// The published image when it is newer than the current one; `None`: the
    /// current image is that one or newer (a downgrade is never offered, so an
    /// older signed release served again changes nothing).
    pub fn check(&self) -> Result<Option<ImageOffer>, AppError> {
        let releases = self
            .releases
            .ok_or(AppError::Release(ReleaseRefusal::NotPublished))?;
        let offer = releases
            .offer(self.guest_protocol)
            .step("ask for the published image")?;
        let current = self.images.current().step("find the guest image")?;
        Ok(match current {
            Some(c) if c.id >= offer.image && c.fits(self.guest_protocol) => None,
            _ => Some(offer),
        })
    }

    /// Downloads `offer`, imports it and makes it current. The downloaded files
    /// go once imported; a failed or cancelled try keeps them for the next. An
    /// image that is not the one offered is refused (and its files go: they
    /// would only give the same again).
    pub fn install(
        &self,
        offer: &ImageOffer,
        progress: &mut dyn FnMut(ImageProgress),
        cancel: &AtomicBool,
    ) -> Result<ImageInstalled, AppError> {
        let releases = self
            .releases
            .ok_or(AppError::Release(ReleaseRefusal::NotPublished))?;
        let dir = releases
            .download(offer, progress, cancel)
            .step("download the guest image")?;
        progress(ImageProgress {
            step: ImageStep::Import,
            done: offer.bytes,
            total: offer.bytes,
        });
        let id = match self
            .images
            .import_checked(&dir, &offer.image, offer.guest_protocol)
            .step("import the guest image")
        {
            Ok(id) => id,
            Err(err @ AppError::Release(ReleaseRefusal::Untrusted)) => {
                let _ = releases.clear();
                return Err(err);
            }
            Err(err) => return Err(err),
        };
        let cleared = releases.clear();
        if id != offer.image {
            return Err(AppError::Release(ReleaseRefusal::Untrusted));
        }
        Ok(ImageInstalled {
            id,
            leftover: cleared.err().map(|e| e.to_string()),
        })
    }
}

#[cfg(test)]
#[path = "image_update_tests.rs"]
mod tests;
