//! Applications' own icons as cached data URLs, for the external-app connect
//! picker and the browsers in Settings: a macOS bundle's `.icns` as a `64x64`
//! PNG, and on Linux the icon a `.desktop` entry names, from the hicolor theme
//! or `pixmaps` (`desktop_icons.rs`).
//!
//! Security boundary: reads only regular `.icns` files inside `Contents/Resources`,
//! invokes `/usr/libexec/PlistBuddy` and `/usr/bin/sips` directly (no shell),
//! uses a private `0o700` temp dir removed on drop, and caps PNG size at 256 KiB.

use std::path::Path;

/// Validates an icon filename from `Info.plist` and ensures it ends with `.icns`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn sanitize_icon_filename(raw: &str) -> Option<String> {
    if raw.trim().is_empty()
        || raw.starts_with('.')
        || raw.contains(['/', '\\'])
        || raw.contains("..")
        || raw.chars().any(char::is_control)
    {
        return None;
    }
    if Path::new(raw)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("icns"))
    {
        Some(raw.to_owned())
    } else {
        Some(format!("{raw}.icns"))
    }
}

/// Returns a `data:image/png;base64,...` icon for `bundle`, cached by bundle
/// path and `Info.plist`/bundle modification time.
#[cfg(target_os = "macos")]
pub fn bundle_icon_data_url(bundle: &Path) -> Option<String> {
    macos::bundle_icon_data_url(bundle)
}

#[cfg(not(target_os = "macos"))]
pub fn bundle_icon_data_url(_bundle: &Path) -> Option<String> {
    None
}

/// A Chromium browser's own small logo (`product_logo_32.png` in its
/// framework's resources), as a `data:` URL byte for byte. Its app icon is
/// drawn for the Dock and may carry a tile around the mark (Brave's is a
/// white one); the small logo is the mark alone, transparent around it.
#[cfg(target_os = "macos")]
pub fn product_logo_data_url(bundle: &Path) -> Option<String> {
    macos::product_logo_data_url(bundle)
}

#[cfg(not(target_os = "macos"))]
pub fn product_logo_data_url(_bundle: &Path) -> Option<String> {
    None
}

#[path = "desktop_icons.rs"]
mod desktop;

/// The icon the first of the freedesktop `.desktop` `entries` found names, as
/// a `data:` URL (cached by the entries' names). Linux's way; a Mac has none.
pub fn desktop_entry_icon_data_url(entries: &[&str]) -> Option<String> {
    desktop::cached(entries)
}

#[cfg(target_os = "macos")]
mod macos {
    use std::collections::HashMap;
    use std::fs;
    use std::os::unix::fs::DirBuilderExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::{Mutex, OnceLock, PoisonError};
    use std::time::SystemTime;

    use rand::{Rng, rng};

    use super::sanitize_icon_filename;

    const PLIST_BUDDY_BIN: &str = "/usr/libexec/PlistBuddy";
    const SIPS_BIN: &str = "/usr/bin/sips";
    const ICON_SIZE_PX: &str = "64";
    const MAX_PNG_BYTES: usize = 256 * 1024;
    const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    const PLIST_KEYS: [&str; 2] = ["Print :CFBundleIconFile", "Print :CFBundleIconName"];
    const FALLBACKS: [&str; 3] = ["icon.icns", "AppIcon.icns", "electron.icns"];
    const PRODUCT_LOGO: &str = "product_logo_32.png";

    type IconCache = Mutex<HashMap<PathBuf, (Option<SystemTime>, Option<String>)>>;
    static ICON_CACHE: OnceLock<IconCache> = OnceLock::new();

    struct TempIconDir(PathBuf);

    impl TempIconDir {
        fn create() -> Option<Self> {
            let path = std::env::temp_dir().join(format!("anclav-icon-{:032x}", rng().random::<u128>()));
            fs::DirBuilder::new().mode(0o700).create(&path).ok()?;
            Some(Self(path))
        }
    }

    impl Drop for TempIconDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn bundle_mtime(bundle: &Path) -> Option<SystemTime> {
        fs::metadata(bundle.join("Contents").join("Info.plist"))
            .or_else(|_| fs::metadata(bundle))
            .ok()
            .and_then(|meta| meta.modified().ok())
    }

    fn read_plist_icon(plist: &Path, command: &str) -> Option<String> {
        let output = Command::new(PLIST_BUDDY_BIN)
            .arg("-c")
            .arg(command)
            .arg(plist)
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let text = String::from_utf8(output.stdout).ok()?;
        sanitize_icon_filename(text.trim_end_matches(['\r', '\n']))
    }

    fn verified_resource_file(resources: &Path, canon_root: &Path, name: &str) -> Option<PathBuf> {
        let candidate = resources.join(name);
        if !fs::symlink_metadata(&candidate).ok()?.file_type().is_file() {
            return None;
        }
        let canon = fs::canonicalize(&candidate).ok()?;
        canon.starts_with(canon_root).then_some(canon)
    }

    fn find_icns_file(bundle: &Path) -> Option<PathBuf> {
        let resources = bundle.join("Contents").join("Resources");
        let canon_root = fs::canonicalize(&resources).ok()?;
        let plist = bundle.join("Contents").join("Info.plist");
        let mut candidates = Vec::with_capacity(PLIST_KEYS.len() + FALLBACKS.len());
        if plist.is_file() {
            for cmd in PLIST_KEYS {
                if let Some(name) = read_plist_icon(&plist, cmd) {
                    candidates.push(name);
                }
            }
        }
        candidates.extend(FALLBACKS.into_iter().map(str::to_owned));
        candidates
            .into_iter()
            .find_map(|name| verified_resource_file(&resources, &canon_root, &name))
    }

    fn convert_icns_to_data_url(icns: &Path) -> Option<String> {
        let tmp = TempIconDir::create()?;
        let out_png = tmp.0.join("icon.png");
        let status = Command::new(SIPS_BIN)
            .args(["-s", "format", "png", "-Z", ICON_SIZE_PX])
            .arg(icns)
            .arg("--out")
            .arg(&out_png)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .ok()?;
        if !status.success() {
            return None;
        }
        png_data_url(&out_png)
    }

    /// A regular PNG file of at most [`MAX_PNG_BYTES`] as a `data:` URL, unchanged.
    fn png_data_url(path: &Path) -> Option<String> {
        let max_bytes = u64::try_from(MAX_PNG_BYTES).ok()?;
        let meta = fs::metadata(path).ok()?;
        if !meta.file_type().is_file() || meta.len() == 0 || meta.len() > max_bytes {
            return None;
        }
        let bytes = fs::read(path).ok()?;
        if bytes.len() > MAX_PNG_BYTES || !bytes.starts_with(PNG_SIGNATURE) {
            return None;
        }
        Some(format!("data:image/png;base64,{}", crate::bridge::encode(&bytes)))
    }

    /// `product_logo_32.png` in one of the bundle's frameworks, inside the bundle.
    fn find_product_logo(bundle: &Path) -> Option<PathBuf> {
        let root = fs::canonicalize(bundle).ok()?;
        fs::read_dir(bundle.join("Contents").join("Frameworks"))
            .ok()?
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".framework"))
            .find_map(|e| {
                let logo = fs::canonicalize(e.path().join("Resources").join(PRODUCT_LOGO)).ok()?;
                logo.starts_with(&root).then_some(logo)
            })
    }

    pub(super) fn product_logo_data_url(bundle: &Path) -> Option<String> {
        cached(&bundle.join(PRODUCT_LOGO), bundle, || {
            find_product_logo(bundle).and_then(|p| png_data_url(&p))
        })
    }

    pub(super) fn bundle_icon_data_url(bundle: &Path) -> Option<String> {
        cached(bundle, bundle, || {
            find_icns_file(bundle).and_then(|icns| convert_icns_to_data_url(&icns))
        })
    }

    /// `make()` cached under `key` while `bundle` keeps its modification time.
    fn cached(key: &Path, bundle: &Path, make: impl FnOnce() -> Option<String>) -> Option<String> {
        let mtime = bundle_mtime(bundle);
        let cache = ICON_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        if let Some((cached_mtime, cached_icon)) =
            cache.lock().unwrap_or_else(PoisonError::into_inner).get(key)
            && *cached_mtime == mtime
        {
            return cached_icon.clone();
        }
        let icon = make();
        cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key.to_path_buf(), (mtime, icon.clone()));
        icon
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_icon_filenames() {
        for bad in [
            "",
            "   ",
            ".",
            "..",
            ".icns",
            "../secret",
            "foo/bar",
            "foo\\bar",
            "a..b.icns",
            "icon\0.icns",
            "icon\n.icns",
            "icon\x1b",
        ] {
            assert_eq!(sanitize_icon_filename(bad), None, "raw={bad:?}");
        }
        for (raw, want) in [
            ("icon", "icon.icns"),
            ("AppIcon", "AppIcon.icns"),
            ("VSCodium.icns", "VSCodium.icns"),
            ("AppIcon.ICNS", "AppIcon.ICNS"),
        ] {
            assert_eq!(sanitize_icon_filename(raw).as_deref(), Some(want));
        }
    }

    /// 32×32: a filled circle, the corners fully transparent.
    #[cfg(target_os = "macos")]
    const TRANSPARENT_PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAYAAABzenr0AAAAhklEQVR42u2W3Q2AIBCDoRM4gTM5qjM5gRvoAqLH3TWQ2D6a9CeSwFeK9HdVj+nc1uvp+7IflTagVdqSdQwY5T0eMMp7vGCVWzPALLdkgV3+lYnR98B8Axi//y1bR6AB8w3wPKmRF1JHgCyy8QIKokQTpSNkYFUkA1ls5/UiEzA9nuFYLkk3+Rs8LhYPfMsAAAAASUVORK5CYII=";

    #[cfg(target_os = "macos")]
    fn decoded(url: &str) -> Vec<u8> {
        use base64::Engine as _;
        let b64 = url.strip_prefix("data:image/png;base64,").unwrap();
        base64::engine::general_purpose::STANDARD.decode(b64).unwrap()
    }

    /// The PNG colour type in the header: 6 is RGB with an alpha channel.
    #[cfg(target_os = "macos")]
    const PNG_COLOUR_TYPE_AT: usize = 25;

    #[cfg(target_os = "macos")]
    #[test]
    fn a_transparent_icon_stays_transparent() {
        use base64::Engine as _;
        let png = base64::engine::general_purpose::STANDARD
            .decode(TRANSPARENT_PNG)
            .unwrap();
        let dir = tempfile::tempdir().unwrap();

        // The app icon (`.icns`, made with sips) through the conversion.
        let app = dir.path().join("Some.app");
        let resources = app.join("Contents/Resources");
        std::fs::create_dir_all(&resources).unwrap();
        let src = dir.path().join("icon.png");
        std::fs::write(&src, &png).unwrap();
        let made = std::process::Command::new("/usr/bin/sips")
            .args(["-s", "format", "icns"])
            .arg(&src)
            .arg("--out")
            .arg(resources.join("AppIcon.icns"))
            .output()
            .unwrap();
        assert!(made.status.success());
        let out = decoded(&bundle_icon_data_url(&app).unwrap());
        assert_eq!(out[PNG_COLOUR_TYPE_AT], 6, "the alpha channel is kept");

        // A Chromium browser's small logo, passed on byte for byte.
        let browser = dir.path().join("Browser.app");
        let fw = browser.join("Contents/Frameworks/Browser Framework.framework/Versions/1/Resources");
        std::fs::create_dir_all(&fw).unwrap();
        std::os::unix::fs::symlink(
            "Versions/1/Resources",
            browser.join("Contents/Frameworks/Browser Framework.framework/Resources"),
        )
        .unwrap();
        std::fs::write(fw.join("product_logo_32.png"), &png).unwrap();
        assert_eq!(decoded(&product_logo_data_url(&browser).unwrap()), png);
        assert_eq!(product_logo_data_url(&app), None, "no framework, no logo");
    }

    #[test]
    fn missing_bundle_returns_none_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(bundle_icon_data_url(&dir.path().join("Missing.app")), None);
        let empty = dir.path().join("Empty.app");
        std::fs::create_dir(&empty).unwrap();
        assert_eq!(bundle_icon_data_url(&empty), None);
    }
}
