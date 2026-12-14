//! Extracts native macOS app bundle icons (`.icns`) as cached `64x64` PNG
//! data URLs for the external-app connect picker.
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
        let max_bytes = u64::try_from(MAX_PNG_BYTES).ok()?;
        let meta = fs::symlink_metadata(&out_png).ok()?;
        if !meta.file_type().is_file() || meta.len() == 0 || meta.len() > max_bytes {
            return None;
        }
        let bytes = fs::read(&out_png).ok()?;
        if bytes.len() > MAX_PNG_BYTES || !bytes.starts_with(PNG_SIGNATURE) {
            return None;
        }
        Some(format!("data:image/png;base64,{}", crate::bridge::encode(&bytes)))
    }

    pub(super) fn bundle_icon_data_url(bundle: &Path) -> Option<String> {
        let mtime = bundle_mtime(bundle);
        let cache = ICON_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        if let Some((cached_mtime, cached_icon)) =
            cache.lock().unwrap_or_else(PoisonError::into_inner).get(bundle)
            && *cached_mtime == mtime
        {
            return cached_icon.clone();
        }
        let icon = find_icns_file(bundle).and_then(|icns| convert_icns_to_data_url(&icns));
        cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(bundle.to_path_buf(), (mtime, icon.clone()));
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

    #[test]
    fn missing_bundle_returns_none_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(bundle_icon_data_url(&dir.path().join("Missing.app")), None);
        let empty = dir.path().join("Empty.app");
        std::fs::create_dir(&empty).unwrap();
        assert_eq!(bundle_icon_data_url(&empty), None);
    }
}
