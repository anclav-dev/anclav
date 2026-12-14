use std::cell::RefCell;
use std::path::{Path, PathBuf};

use super::*;
use crate::fakes::{FAKE_PROTOCOL, fake_image};
use crate::ports::{BaseImage, PortResult};

const NEW: &str = "debian-13-20261210t071538z";

/// The published image `NEW`, or a refusal; what the downloads were told.
struct Published {
    offer: Result<ImageOffer, ReleaseRefusal>,
    download: Result<(), ReleaseRefusal>,
    cleared: RefCell<bool>,
    /// Removing the downloaded files fails.
    clear_fails: bool,
}

impl Published {
    fn new() -> Self {
        Self {
            offer: Ok(ImageOffer {
                image: NEW.into(),
                guest_protocol: FAKE_PROTOCOL,
                bytes: 400,
            }),
            download: Ok(()),
            cleared: RefCell::new(false),
            clear_fails: false,
        }
    }
}

impl ImageReleases for Published {
    fn offer(&self, _: u32) -> PortResult<ImageOffer> {
        self.offer.clone().map_err(Into::into)
    }
    fn download(
        &self,
        offer: &ImageOffer,
        progress: &mut dyn FnMut(ImageProgress),
        _: &AtomicBool,
    ) -> PortResult<PathBuf> {
        self.download?;
        progress(ImageProgress {
            step: ImageStep::Download,
            done: offer.bytes,
            total: offer.bytes,
        });
        Ok(PathBuf::from(format!("/downloads/{}", offer.image)))
    }
    fn clear(&self) -> PortResult<()> {
        *self.cleared.borrow_mut() = true;
        if self.clear_fails {
            return Err("permission denied".into());
        }
        Ok(())
    }
}

/// The current image (or none) and the folders imported; `makes` and `protocol`
/// are what the downloaded folder's manifest claims (the offered ones unless a
/// test says otherwise).
struct Images {
    current: Option<BaseImage>,
    imported: RefCell<Vec<PathBuf>>,
    makes: &'static str,
    protocol: u32,
}

impl Images {
    fn with(current: Option<BaseImage>) -> Self {
        Self {
            current,
            imported: RefCell::default(),
            makes: NEW,
            protocol: FAKE_PROTOCOL,
        }
    }
}

impl ImageCatalog for Images {
    fn current(&self) -> PortResult<Option<BaseImage>> {
        Ok(self.current.clone())
    }
    fn get(&self, id: &str) -> PortResult<BaseImage> {
        Ok(fake_image(id))
    }
}

impl ImageImport for Images {
    fn import_checked(&self, dir: &Path, expected_id: &str, expected_protocol: u32) -> PortResult<String> {
        if self.makes != expected_id || self.protocol != expected_protocol {
            return Err(ReleaseRefusal::Untrusted.into());
        }
        self.imported.borrow_mut().push(dir.to_owned());
        Ok(self.makes.into())
    }
}

fn update<'a>(r: Option<&'a Published>, i: &'a Images) -> ImageUpdate<'a, Published, Images> {
    ImageUpdate {
        releases: r,
        images: i,
        guest_protocol: FAKE_PROTOCOL,
    }
}

#[test]
fn a_first_run_is_offered_the_published_image_and_imports_what_arrived() {
    let published = Published::new();
    let images = Images::with(None);
    let offer = update(Some(&published), &images).check().unwrap().unwrap();
    assert_eq!(offer.image, NEW);
    let mut steps = Vec::new();
    let installed = update(Some(&published), &images)
        .install(&offer, &mut |p| steps.push(p.step), &AtomicBool::new(false))
        .unwrap();
    assert_eq!(installed.id, NEW);
    assert_eq!(installed.leftover, None);
    assert_eq!(
        *images.imported.borrow(),
        [PathBuf::from(format!("/downloads/{NEW}"))]
    );
    assert_eq!(steps, [ImageStep::Download, ImageStep::Import]);
    assert!(
        *published.cleared.borrow(),
        "the downloaded copy goes once imported"
    );
}

#[test]
fn the_same_or_a_newer_image_is_not_offered_again_but_a_misfit_is_replaced() {
    let published = Published::new();
    for (have, offered) in [
        (NEW, false),
        ("debian-13-20270101t000000z", false),
        ("debian-13-20250101t000000z", true),
    ] {
        let images = Images::with(Some(fake_image(have)));
        assert_eq!(
            update(Some(&published), &images).check().unwrap().is_some(),
            offered,
            "{have}"
        );
    }
    let mut old = fake_image("debian-13-20270101t000000z");
    old.guest_protocol = Some(FAKE_PROTOCOL + 1);
    let images = Images::with(Some(old));
    assert!(update(Some(&published), &images).check().unwrap().is_some());
}

#[test]
fn nowhere_to_fetch_from_and_refusals_reach_the_page_typed() {
    let images = Images::with(None);
    assert!(matches!(
        update(None, &images).check(),
        Err(AppError::Release(ReleaseRefusal::NotPublished))
    ));
    let mut published = Published::new();
    published.offer = Err(ReleaseRefusal::OtherVersion);
    assert!(matches!(
        update(Some(&published), &images).check(),
        Err(AppError::Release(ReleaseRefusal::OtherVersion))
    ));
    let mut damaged = Published::new();
    damaged.download = Err(ReleaseRefusal::Untrusted);
    let offer = Published::new().offer.unwrap();
    let err = update(Some(&damaged), &images)
        .install(&offer, &mut |_| {}, &AtomicBool::new(false))
        .unwrap_err();
    assert!(
        matches!(err, AppError::Release(ReleaseRefusal::Untrusted)),
        "{err}"
    );
    assert!(
        images.imported.borrow().is_empty(),
        "nothing unchecked is imported"
    );
    assert!(!*damaged.cleared.borrow(), "what arrived stays for the next try");
}

#[test]
fn files_that_cannot_be_removed_after_an_import_do_not_undo_it() {
    let mut published = Published::new();
    published.clear_fails = true;
    let images = Images::with(None);
    let offer = published.offer.clone().unwrap();
    let installed = update(Some(&published), &images)
        .install(&offer, &mut |_| {}, &AtomicBool::new(false))
        .unwrap();
    assert_eq!(installed.id, NEW);
    assert!(
        installed
            .leftover
            .is_some_and(|why| why.contains("permission denied")),
        "the caller is told, to log it"
    );
}

#[test]
fn an_import_that_is_not_the_offered_image_is_refused() {
    let published = Published::new();
    let mut images = Images::with(None);
    images.makes = "debian-13-20250101t000000z";
    let offer = published.offer.clone().unwrap();
    let err = update(Some(&published), &images)
        .install(&offer, &mut |_| {}, &AtomicBool::new(false))
        .unwrap_err();
    assert!(
        matches!(err, AppError::Release(ReleaseRefusal::Untrusted)),
        "{err}"
    );
    assert!(
        images.imported.borrow().is_empty(),
        "never imported on id mismatch"
    );
    assert!(*published.cleared.borrow(), "its files would give the same again");

    let published = Published::new();
    let mut images = Images::with(None);
    images.protocol = FAKE_PROTOCOL + 1;
    let err = update(Some(&published), &images)
        .install(&offer, &mut |_| {}, &AtomicBool::new(false))
        .unwrap_err();
    assert!(
        matches!(err, AppError::Release(ReleaseRefusal::Untrusted)),
        "{err}"
    );
    assert!(
        images.imported.borrow().is_empty(),
        "never imported on protocol mismatch"
    );
    assert!(*published.cleared.borrow(), "its files would give the same again");
}
