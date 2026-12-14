use super::*;
use crate::fakes::fake_image;
use crate::ports::BaseImage;

struct FakeCamoufox(Result<CamoufoxRelease, String>);

impl CamoufoxReleases for FakeCamoufox {
    fn latest(&self) -> PortResult<CamoufoxRelease> {
        self.0.clone().map_err(Into::into)
    }
}

struct ImageWithBrowser {
    image: Option<BaseImage>,
    browser_version: Option<String>,
    override_tag: Option<String>,
}

impl ImageCatalog for ImageWithBrowser {
    fn current(&self) -> PortResult<Option<BaseImage>> {
        Ok(self.image.clone())
    }

    fn get(&self, id: &str) -> PortResult<BaseImage> {
        Ok(fake_image(id))
    }

    fn current_browser_version(&self) -> PortResult<Option<String>> {
        Ok(self.browser_version.clone())
    }

    fn browser_override(&self) -> PortResult<Option<BrowserOverride>> {
        Ok(self.override_tag.as_ref().map(|tag| BrowserOverride {
            tag: tag.clone(),
            sha256: "a".repeat(64),
            disk: "/override/camoufox-override.iso".into(),
        }))
    }
}

#[test]
fn validates_safe_camoufox_tags_strictly() {
    assert!(is_valid_camoufox_tag("v159.0-beta.44"));
    assert!(is_valid_camoufox_tag("v135.0.1_rc1"));
    assert!(!is_valid_camoufox_tag(""));
    assert!(!is_valid_camoufox_tag("../evil"));
    assert!(!is_valid_camoufox_tag("v159.0..beta"));
    assert!(!is_valid_camoufox_tag(".hidden"));
    assert!(!is_valid_camoufox_tag("-flag"));
    assert!(!is_valid_camoufox_tag("v159/44"));
    assert!(!is_valid_camoufox_tag("v159 44"));
    assert!(!is_valid_camoufox_tag(&"v".repeat(65)));
}

#[test]
fn newer_tag_handles_semver_betas_rcs_and_stable() {
    assert!(is_newer_tag("v159.0-beta.43", "v159.0-beta.44"));
    assert!(is_newer_tag("v159.0-beta.9", "v159.0-beta.10"));
    assert!(is_newer_tag("v159.0-alpha.5", "v159.0-beta.1"));
    assert!(is_newer_tag("v159.0-beta.43", "v159.0-rc.1"));
    assert!(is_newer_tag("v159.0-beta.43", "v159.0"));
    assert!(is_newer_tag("v159.0-rc.2", "v159.0"));
    assert!(is_newer_tag("v159.0", "v159.0.1"));
    assert!(is_newer_tag("v159.0-beta.43", "v160.0-beta.1"));
    assert!(is_newer_tag("159.0-beta.43", "v159.0-beta.44"));
    assert!(is_newer_tag("v135.0.1-beta.24", "v159.0-beta.43"));

    assert!(!is_newer_tag("v159.0-beta.43", "v159.0-beta.43"));
    assert!(!is_newer_tag("v159.0-beta.43", "v159.0-beta.43+build1"));
    assert!(!is_newer_tag("v159.0-beta.44", "v159.0-beta.43"));
    assert!(!is_newer_tag("v159.0", "v159.0-beta.99"));
    assert!(!is_newer_tag("v159.0", "v159.0.0"));
    assert!(!is_newer_tag("v159.0-beta.43", ""));
    assert!(!is_newer_tag("nightly", "v159.0-beta.44"));
    assert!(!is_newer_tag("v159.0-beta.43", "v159.0-"));
}

#[test]
fn service_prefers_override_over_manifest_and_pinned_fallback() {
    let release = CamoufoxRelease {
        tag_name: "v159.0-beta.44".into(),
        name: Some("Camoufox 159.0 beta 44".into()),
        published_at: Some("2026-12-10T10:00:00Z".into()),
        html_url: Some("https://github.com/daijro/camoufox/releases/tag/v159.0-beta.44".into()),
        release_notes: "Fixes".into(),
        prerelease: true,
        has_arm64_asset: true,
        asset_name: Some("camoufox-159.0-beta.44-lin.arm64.zip".into()),
        asset_url: Some(
            "https://github.com/daijro/camoufox/releases/download/v159.0-beta.44/camoufox-159.0-beta.44-lin.arm64.zip"
                .into(),
        ),
        asset_bytes: Some(320_000_000),
        asset_sha256: Some("a".repeat(64)),
    };
    let releases = FakeCamoufox(Ok(release));

    // No override, no manifest version -> falls back to PINNED_CAMOUFOX_TAG.
    let images = ImageWithBrowser {
        image: Some(fake_image("img-1")),
        browser_version: None,
        override_tag: None,
    };
    let report = BrowserUpdateService {
        releases: &releases,
        images: &images,
    }
    .check()
    .unwrap();
    assert_eq!(report.current_tag, PINNED_CAMOUFOX_TAG);
    assert!(report.update_available);
    assert!(report.browser_installed_in_image);
    assert!(!report.override_installed);
    assert_eq!(report.override_tag, None);

    // Override installed matches latest -> up to date even if image manifest is older!
    let images = ImageWithBrowser {
        image: Some(fake_image("img-1")),
        browser_version: Some("v159.0-beta.43".into()),
        override_tag: Some("v159.0-beta.44".into()),
    };
    let report = BrowserUpdateService {
        releases: &releases,
        images: &images,
    }
    .check()
    .unwrap();
    assert_eq!(report.current_tag, "v159.0-beta.44");
    assert!(!report.update_available);
    assert!(report.override_installed);
    assert_eq!(report.override_tag.as_deref(), Some("v159.0-beta.44"));

    // Recorded manifest version matches latest -> up to date; no browser layer.
    let mut bare = fake_image("img-2");
    bare.browser_layer = None;
    let images = ImageWithBrowser {
        image: Some(bare),
        browser_version: Some("v159.0-beta.44".into()),
        override_tag: None,
    };
    let report = BrowserUpdateService {
        releases: &releases,
        images: &images,
    }
    .check()
    .unwrap();
    assert_eq!(report.current_tag, "v159.0-beta.44");
    assert!(!report.update_available);
    assert!(!report.browser_installed_in_image);
    assert!(!report.override_installed);
}

#[test]
fn older_or_equal_override_never_shadows_newer_guest_image() {
    let release = CamoufoxRelease {
        tag_name: "v159.0-beta.45".into(),
        name: Some("Camoufox 159.0 beta 45".into()),
        published_at: Some("2026-12-11T10:00:00Z".into()),
        html_url: Some("https://github.com/daijro/camoufox/releases/tag/v159.0-beta.45".into()),
        release_notes: "Fixes".into(),
        prerelease: true,
        has_arm64_asset: true,
        asset_name: Some("camoufox-159.0-beta.45-lin.arm64.zip".into()),
        asset_url: Some(
            "https://github.com/daijro/camoufox/releases/download/v159.0-beta.45/camoufox-159.0-beta.45-lin.arm64.zip"
                .into(),
        ),
        asset_bytes: Some(320_000_000),
        asset_sha256: Some("b".repeat(64)),
    };
    let releases = FakeCamoufox(Ok(release));

    // Stale override (beta.44) must NEVER shadow a newer guest image (beta.45).
    let images = ImageWithBrowser {
        image: Some(fake_image("img-newer")),
        browser_version: Some("v159.0-beta.45".into()),
        override_tag: Some("v159.0-beta.44".into()),
    };
    assert_eq!(active_browser_override(&images).unwrap(), None);
    let report = BrowserUpdateService {
        releases: &releases,
        images: &images,
    }
    .check()
    .unwrap();
    assert_eq!(report.current_tag, "v159.0-beta.45");
    assert!(!report.update_available);
    assert!(!report.override_installed);
    assert_eq!(report.override_tag, None);

    // Equal override (beta.45 == beta.45) is also ignored in favour of the image.
    let equal_images = ImageWithBrowser {
        image: Some(fake_image("img-equal")),
        browser_version: Some("v159.0-beta.45".into()),
        override_tag: Some("v159.0-beta.45".into()),
    };
    assert_eq!(active_browser_override(&equal_images).unwrap(), None);
    let report = BrowserUpdateService {
        releases: &releases,
        images: &equal_images,
    }
    .check()
    .unwrap();
    assert_eq!(report.current_tag, "v159.0-beta.45");
    assert!(!report.override_installed);
    assert_eq!(report.override_tag, None);
}
