//! Reading copied host files (Finder `Cmd+C`) or raw clipboard images
//! (screenshots, «Copy image» from browsers/Preview/messengers) from the
//! macOS `NSPasteboard`, strictly on explicit user Paste in the Files panel.
//!
//! Zero `unsafe`: uses safe `objc2-app-kit` / `objc2-foundation` bindings on
//! the main thread for `NSPasteboard` inspection, and macOS's built-in
//! `/usr/bin/sips` for TIFF → PNG conversion when a native app places only
//! TIFF bytes on the pasteboard.

use std::fs::{DirBuilder, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use rand::{Rng, rng};
use tauri::AppHandle;

#[cfg(target_os = "macos")]
const FILE_URL_TYPE: &str = "public.file-url";
#[cfg(target_os = "macos")]
const PNG_TYPE: &str = "public.png";
#[cfg(target_os = "macos")]
const TIFF_TYPE: &str = "public.tiff";
#[cfg(target_os = "macos")]
const JPEG_TYPE: &str = "public.jpeg";

/// Prefix for private temp directories staging pasted clipboard images.
const PASTE_TEMP_PREFIX: &str = "anclav-paste-";

/// Safety cap on raw in-memory clipboard image bytes (64 MiB).
#[cfg(target_os = "macos")]
const MAX_CLIPBOARD_IMAGE_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Tiff,
    Jpeg,
}

#[derive(Debug)]
pub enum ClipboardPayload {
    /// Existing host file paths resolved from Finder file URLs.
    Files(Vec<PathBuf>),
    /// Raw clipboard image bytes when no file URLs are present.
    Image { bytes: Vec<u8>, format: ImageFormat },
    /// Clipboard holds neither files nor an image (e.g. plain text or empty).
    Empty,
}

#[cfg(not(target_os = "macos"))]
#[path = "clipboard_files_linux.rs"]
mod linux;

/// Reads copied file URLs (preferred so Finder icon TIFFs are never pasted)
/// or raw image bytes from the host clipboard.
pub fn read_files_or_image(app: &AppHandle) -> ClipboardPayload {
    #[cfg(target_os = "macos")]
    {
        read_macos(app)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        linux::read_linux()
    }
}

#[cfg(target_os = "macos")]
fn read_macos(app: &AppHandle) -> ClipboardPayload {
    use std::collections::HashSet;

    use objc2::rc::autoreleasepool;
    use objc2_app_kit::NSPasteboard;
    use objc2_foundation::{NSString, NSURL};

    crate::clipboard::run_on_main_sync(app, |_mtm| {
        autoreleasepool(|_| {
            let pb = NSPasteboard::generalPasteboard();
            let file_url_type = NSString::from_str(FILE_URL_TYPE);
            let mut saw_file_url = false;
            let mut seen = HashSet::new();
            let mut paths = Vec::new();
            if let Some(items) = pb.pasteboardItems() {
                for item in &items {
                    let Some(url_str) = item.stringForType(&file_url_type) else {
                        continue;
                    };
                    saw_file_url = true;
                    let Some(url) = NSURL::URLWithString(&url_str) else {
                        continue;
                    };
                    if !url.isFileURL() {
                        continue;
                    }
                    let resolved = url.filePathURL().unwrap_or(url);
                    let Some(path_str) = resolved.path() else {
                        continue;
                    };
                    let path = PathBuf::from(path_str.to_string());
                    if seen.insert(path.clone()) {
                        paths.push(path);
                    }
                }
            }
            if saw_file_url {
                return ClipboardPayload::Files(paths);
            }
            for (uti, format) in [
                (PNG_TYPE, ImageFormat::Png),
                (TIFF_TYPE, ImageFormat::Tiff),
                (JPEG_TYPE, ImageFormat::Jpeg),
            ] {
                let kind = NSString::from_str(uti);
                if let Some(data) = pb.dataForType(&kind) {
                    let len = data.len();
                    if len > 0 && len <= MAX_CLIPBOARD_IMAGE_BYTES {
                        return ClipboardPayload::Image {
                            bytes: data.to_vec(),
                            format,
                        };
                    }
                }
            }
            ClipboardPayload::Empty
        })
    })
    .unwrap_or(ClipboardPayload::Empty)
}

/// Stages raw clipboard image bytes into a private `0700` temporary directory
/// under `pasted-YYYYMMDD-HHMMSS.{png|jpg}`. Returns `(file_path, temp_dir)`.
/// The caller owns `temp_dir` and must delete it when the upload ends or drops.
pub fn stage_image(bytes: &[u8], format: ImageFormat) -> Option<(PathBuf, PathBuf)> {
    if bytes.is_empty() {
        return None;
    }
    let dir = create_private_temp_dir()?;
    let ext = match format {
        ImageFormat::Png | ImageFormat::Tiff => "png",
        ImageFormat::Jpeg => "jpg",
    };
    let name = pasted_image_name(SystemTime::now(), ext);
    let out_path = dir.join(&name);

    let ok = match format {
        ImageFormat::Png | ImageFormat::Jpeg => write_private_file(&out_path, bytes),
        ImageFormat::Tiff => convert_tiff_to_png(&dir, bytes, &out_path),
    };
    if ok && std::fs::metadata(&out_path).is_ok_and(|m| m.is_file() && m.len() > 0) {
        Some((out_path, dir))
    } else {
        let _ = std::fs::remove_dir_all(&dir);
        None
    }
}

fn convert_tiff_to_png(dir: &std::path::Path, tiff_bytes: &[u8], out_png: &std::path::Path) -> bool {
    let raw_tiff = dir.join("raw.tiff");
    if !write_private_file(&raw_tiff, tiff_bytes) {
        return false;
    }
    let status = std::process::Command::new("/usr/bin/sips")
        .args(["-s", "format", "png"])
        .arg(&raw_tiff)
        .arg("--out")
        .arg(out_png)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    let _ = std::fs::remove_file(&raw_tiff);
    status.is_ok_and(|s| s.success())
}

fn create_private_temp_dir() -> Option<PathBuf> {
    let base = std::env::temp_dir();
    for _ in 0..8 {
        let candidate = base.join(format!("{PASTE_TEMP_PREFIX}{:016x}", rng().random::<u64>()));
        let mut builder = DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        if builder.create(&candidate).is_ok() {
            return Some(candidate);
        }
    }
    None
}

/// Removes stale `anclav-paste-*` directories left behind in `temp_dir` after a
/// crash or abrupt exit. Runs on a background thread at app startup.
pub fn sweep_stale_paste_dirs_soon() {
    std::thread::spawn(|| {
        sweep_stale_paste_dirs_in(&std::env::temp_dir());
    });
}

pub(crate) fn sweep_stale_paste_dirs_in(base: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(base) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if !name.to_str().is_some_and(|n| n.starts_with(PASTE_TEMP_PREFIX)) {
            continue;
        }
        let path = entry.path();
        if std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_dir()) {
            let _ = std::fs::remove_dir_all(&path);
        }
    }
}

fn write_private_file(path: &std::path::Path, bytes: &[u8]) -> bool {
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path).and_then(|mut f| f.write_all(bytes)).is_ok()
}

/// Formats a clean UTC timestamp filename (`pasted-YYYYMMDD-HHMMSS.<ext>`).
pub fn pasted_image_name(now: SystemTime, ext: &str) -> String {
    let secs = now
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
        .cast_signed();
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = rem / 3600;
    let minute = (rem % 3600) / 60;
    let second = rem % 60;
    format!("pasted-{year:04}{month:02}{day:02}-{hour:02}{minute:02}{second:02}.{ext}")
}

/// Howard Hinnant's civil-from-days algorithm (UTC proleptic Gregorian).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097).cast_unsigned();
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe.cast_signed() + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    #[allow(clippy::cast_possible_truncation, reason = "month 1..=12, day 1..=31")]
    (year, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::files::entry_name;

    #[test]
    fn pasted_image_name_is_valid_entry_name_and_matches_utc_timestamp() {
        assert_eq!(pasted_image_name(UNIX_EPOCH, "png"), "pasted-19700101-000000.png");
        // 2026-12-14 09:20:15 UTC = 1797240015
        let ts = UNIX_EPOCH + Duration::from_secs(1_797_240_015);
        let name = pasted_image_name(ts, "png");
        assert_eq!(name, "pasted-20261214-092015.png");
        assert!(entry_name(&name).is_ok());
    }

    #[test]
    fn stage_image_writes_png_in_private_temp_dir_and_rejects_empty() {
        assert!(stage_image(&[], ImageFormat::Png).is_none());
        let png = b"\x89PNG\r\n\x1a\nfake";
        let (path, dir) = stage_image(png, ImageFormat::Png).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), png);
        assert!(path.file_name().unwrap().to_str().unwrap().starts_with("pasted-"));
        assert_eq!(path.extension().and_then(|e| e.to_str()), Some("png"));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!dir.exists());
    }

    #[test]
    fn sweep_stale_paste_dirs_removes_only_paste_dirs() {
        let tmp = tempfile::tempdir().unwrap();
        let stale = tmp.path().join("anclav-paste-deadbeef00000001");
        let keep_dir = tmp.path().join("other-dir");
        let keep_file = tmp.path().join("anclav-paste-not-a-dir");
        std::fs::create_dir(&stale).unwrap();
        std::fs::write(stale.join("pasted.png"), b"png").unwrap();
        std::fs::create_dir(&keep_dir).unwrap();
        std::fs::write(&keep_file, b"keep").unwrap();

        sweep_stale_paste_dirs_in(tmp.path());

        assert!(!stale.exists(), "stale paste dir should be removed");
        assert!(keep_dir.exists(), "unrelated dir must remain");
        assert!(keep_file.exists(), "non-directory must remain");
    }
}
