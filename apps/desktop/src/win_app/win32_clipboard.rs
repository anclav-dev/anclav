//! Safe (0-`unsafe`) Windows clipboard service wrapping [`crate::win_app::win32_ffi`].
//!
//! Enforces the 4 MiB text cap, truncates clipboard PNGs at `IEND` to drop `GlobalSize`
//! heap padding, wraps `CF_DIB` screenshots into `.bmp`, tracks ephemeral secret writes
//! with a monotonic generation + `GetClipboardSequenceNumber()`, and prunes `tmp-paste`.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anclav_win_host::windows_to_wsl;

use crate::win_app::os_ops::{reject_windows_reparse, reject_windows_reparse_existing_ancestor};
use crate::win_app::win32_ffi::{self, ClipboardPastePayload};

pub(crate) const MAX_CLIPBOARD_BYTES: usize = 4 * 1024 * 1024;
const MIN_EPHEMERAL_TTL: Duration = Duration::from_secs(1);
const MAX_EPHEMERAL_TTL: Duration = Duration::from_secs(300);
const TMP_PASTE_MAX_AGE: Duration = Duration::from_secs(5 * 60);
const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const BMP_FILE_HEADER_LEN: usize = 14;
const DIB_INFO_HEADER_LEN: u32 = 40;
const BI_BITFIELDS: u32 = 3;
const BI_ALPHABITFIELDS: u32 = 6;

/// Translated WSL paths read from the Windows clipboard plus whether they are
/// ephemeral `tmp-paste` screenshots that the daemon should unlink after upload.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ClipboardWslFiles {
    pub(crate) paths: Vec<String>,
    pub(crate) ephemeral: bool,
}

#[derive(Debug, Default)]
struct EphemeralTracker {
    generation: u64,
    active: Option<(u64, u32)>,
}

impl EphemeralTracker {
    fn record_ephemeral(&mut self, seq: u32) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        let epoch = self.generation;
        self.active = Some((epoch, seq));
        epoch
    }

    fn invalidate(&mut self) -> Option<u32> {
        self.generation = self.generation.wrapping_add(1);
        self.active.take().map(|(_, seq)| seq)
    }

    fn take_if_matching(&mut self, epoch: u64, seq: u32) -> bool {
        if self.generation == epoch && self.active == Some((epoch, seq)) {
            self.active = None;
            true
        } else {
            false
        }
    }
}

static TRACKER: Mutex<EphemeralTracker> = Mutex::new(EphemeralTracker {
    generation: 0,
    active: None,
});

/// Reads UTF-8 text from the Windows clipboard up to [`MAX_CLIPBOARD_BYTES`].
pub(crate) fn read_utf8() -> Result<String, String> {
    win32_ffi::clipboard_read_utf8(MAX_CLIPBOARD_BYTES)
}

/// Validates PNG signature + chunk framing and slices right after `IEND` so trailing
/// Win32 `GlobalSize` heap padding never breaks downstream metadata stripping.
pub(crate) fn sanitize_clipboard_png(raw: &[u8]) -> Option<&[u8]> {
    if !raw.starts_with(PNG_SIGNATURE) {
        return None;
    }
    let mut pos = PNG_SIGNATURE.len();
    while let Some(header) = raw.get(pos..pos.checked_add(8)?) {
        let len = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
        let kind = &header[4..8];
        if !kind.iter().all(u8::is_ascii_alphabetic) {
            return None;
        }
        if pos == PNG_SIGNATURE.len() && kind != b"IHDR" {
            return None;
        }
        let next = pos.checked_add(12)?.checked_add(len)?;
        if next > raw.len() {
            return None;
        }
        if kind == b"IEND" {
            return (len == 0).then_some(&raw[..next]);
        }
        pos = next;
    }
    None
}

/// Wraps a Win32 `CF_DIB` / `CF_DIBV5` payload in a 14-byte `BITMAPFILEHEADER` so
/// `PrtScn` / `Alt+PrtScn` / Paint screenshots paste as valid `.bmp` files.
pub(crate) fn dib_to_bmp_bytes(dib: &[u8]) -> Option<Vec<u8>> {
    if dib.len() < DIB_INFO_HEADER_LEN as usize {
        return None;
    }
    let bi_size = u32::from_le_bytes([dib[0], dib[1], dib[2], dib[3]]);
    let width = i32::from_le_bytes([dib[4], dib[5], dib[6], dib[7]]);
    let height = i32::from_le_bytes([dib[8], dib[9], dib[10], dib[11]]);
    let planes = u16::from_le_bytes([dib[12], dib[13]]);
    let bit_count = u16::from_le_bytes([dib[14], dib[15]]);
    let compression = u32::from_le_bytes([dib[16], dib[17], dib[18], dib[19]]);
    let clr_used = u32::from_le_bytes([dib[32], dib[33], dib[34], dib[35]]);
    if bi_size < DIB_INFO_HEADER_LEN || (bi_size as usize) > dib.len()
        || width <= 0 || height == 0 || height == i32::MIN || planes != 1
        || !matches!(bit_count, 1 | 4 | 8 | 16 | 24 | 32)
        || !matches!(compression, 0 | 1 | 2 | 3 | 6)
    {
        return None;
    }
    let extra_masks = match (bi_size, compression) {
        (DIB_INFO_HEADER_LEN, BI_BITFIELDS) => 12usize,
        (DIB_INFO_HEADER_LEN, BI_ALPHABITFIELDS) => 16usize,
        _ => 0usize,
    };
    let color_entries = if clr_used > 0 { clr_used as usize } else if bit_count <= 8 { 1usize << bit_count } else { 0usize };
    let pixel_offset = (bi_size as usize)
        .checked_add(extra_masks)?
        .checked_add(color_entries.checked_mul(4)?)?;
    if pixel_offset > dib.len() {
        return None;
    }
    let bf_off_bits = u32::try_from(BMP_FILE_HEADER_LEN.checked_add(pixel_offset)?).ok()?;
    let file_size = u32::try_from(BMP_FILE_HEADER_LEN.checked_add(dib.len())?).ok()?;
    let mut out = Vec::with_capacity(BMP_FILE_HEADER_LEN.checked_add(dib.len())?);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&file_size.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&bf_off_bits.to_le_bytes());
    out.extend_from_slice(dib);
    Some(out)
}

/// Reads dropped files (`CF_HDROP`) or a screenshot (`PNG` / `CF_DIB`) from the Windows
/// clipboard, validates reparse points, persists screenshots into `%LOCALAPPDATA%\anclav\tmp-paste\`
/// (pruning files older than 5 minutes), and returns translated WSL `/mnt/...` paths.
pub(crate) fn read_files_or_image_wsl() -> Result<ClipboardWslFiles, String> {
    match win32_ffi::clipboard_read_files_or_image()? {
        ClipboardPastePayload::Files(paths) => {
            let mut out = Vec::with_capacity(paths.len());
            for path in paths {
                let wsl = windows_to_wsl(&path.to_string_lossy()).map_err(|e| e.to_string())?;
                reject_windows_reparse(&path).map_err(shell_err_detail)?;
                out.push(wsl);
            }
            Ok(ClipboardWslFiles { paths: out, ephemeral: false })
        }
        ClipboardPastePayload::Png(bytes) => {
            let clean = sanitize_clipboard_png(&bytes)
                .ok_or_else(|| "clipboard PNG payload is invalid or truncated".to_owned())?;
            let dir = tmp_paste_dir()?;
            let file_path = save_clipboard_image(&dir, clean, "png")?;
            let wsl = windows_to_wsl(&file_path.to_string_lossy()).map_err(|e| e.to_string())?;
            Ok(ClipboardWslFiles { paths: vec![wsl], ephemeral: true })
        }
        ClipboardPastePayload::Dib(bytes) => {
            let bmp = dib_to_bmp_bytes(&bytes)
                .ok_or_else(|| "clipboard DIB payload is invalid".to_owned())?;
            let dir = tmp_paste_dir()?;
            let file_path = save_clipboard_image(&dir, &bmp, "bmp")?;
            let wsl = windows_to_wsl(&file_path.to_string_lossy()).map_err(|e| e.to_string())?;
            Ok(ClipboardWslFiles { paths: vec![wsl], ephemeral: true })
        }
        ClipboardPastePayload::Empty => Ok(ClipboardWslFiles { paths: Vec::new(), ephemeral: false }),
    }
}

fn tmp_paste_dir() -> Result<PathBuf, String> {
    let base = std::env::var_os("LOCALAPPDATA").ok_or_else(|| "LOCALAPPDATA is unset".to_owned())?;
    Ok(PathBuf::from(base).join("anclav").join("tmp-paste"))
}

fn is_tmp_paste_name(name: &str) -> bool {
    name.starts_with("clipboard-")
        && Path::new(name)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("png") || ext.eq_ignore_ascii_case("bmp"))
}

fn save_clipboard_image(dir: &Path, bytes: &[u8], ext: &str) -> Result<PathBuf, String> {
    reject_windows_reparse_existing_ancestor(dir).map_err(shell_err_detail)?;
    std::fs::create_dir_all(dir).map_err(|e| format!("tmp-paste mkdir failed: {e}"))?;
    reject_windows_reparse(dir).map_err(shell_err_detail)?;
    prune_stale_tmp_files(dir, SystemTime::now());
    let ts = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let file_path = dir.join(format!("clipboard-{ts}-{:016x}.{ext}", rand::random::<u64>()));
    let mut f = OpenOptions::new().write(true).create_new(true).open(&file_path)
        .map_err(|e| format!("tmp-paste create failed: {e}"))?;
    f.write_all(bytes).and_then(|()| f.flush()).map_err(|e| format!("tmp-paste write failed: {e}"))?;
    Ok(file_path)
}

/// Removes all `clipboard-*.png` and `clipboard-*.bmp` files in `%LOCALAPPDATA%\anclav\tmp-paste\`.
pub(crate) fn clear_tmp_paste_dir() {
    if let Ok(dir) = tmp_paste_dir() {
        clear_tmp_paste_in(&dir);
    }
}

fn remove_tmp_paste_files(dir: &Path, older_than: Option<SystemTime>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else { continue };
        if !ft.is_file() || ft.is_symlink() || !is_tmp_paste_name(&entry.file_name().to_string_lossy()) {
            continue;
        }
        if let Some(now) = older_than {
            let expired = entry
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| now.duration_since(t).is_ok_and(|age| age > TMP_PASTE_MAX_AGE));
            if !expired {
                continue;
            }
        }
        let _ = std::fs::remove_file(entry.path());
    }
}

fn clear_tmp_paste_in(dir: &Path) {
    if reject_windows_reparse(dir).is_ok() { remove_tmp_paste_files(dir, None); }
}

fn prune_stale_tmp_files(dir: &Path, now: SystemTime) { remove_tmp_paste_files(dir, Some(now)); }

fn shell_err_detail(err: anclav_win_host::WinShellError) -> String {
    err.params["detail"].as_str().map_or(err.code, str::to_owned)
}

/// Writes ordinary (non-ephemeral) UTF-8 text to the Windows clipboard and
/// cancels any pending ephemeral auto-clear timer.
pub(crate) fn write_utf8(text: &str) -> Result<(), String> {
    if text.len() > MAX_CLIPBOARD_BYTES {
        return Err("clipboard text exceeds 4 MiB limit".into());
    }
    let _seq = win32_ffi::clipboard_write_utf8(text, false)?;
    let _ = TRACKER.lock().unwrap_or_else(PoisonError::into_inner).invalidate();
    Ok(())
}

/// Writes an ephemeral secret to the Windows clipboard with history/cloud/monitor
/// exclusion markers and schedules automatic sequence-guarded clearing after `ttl`.
pub(crate) fn write_ephemeral(text: &str, ttl: Duration) -> Result<(), String> {
    if text.len() > MAX_CLIPBOARD_BYTES {
        return Err("clipboard text exceeds 4 MiB limit".into());
    }
    let seq = win32_ffi::clipboard_write_utf8(text, true)?;
    let epoch = TRACKER.lock().unwrap_or_else(PoisonError::into_inner).record_ephemeral(seq);
    let clamped = ttl.clamp(MIN_EPHEMERAL_TTL, MAX_EPHEMERAL_TTL);

    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(async move {
            tokio::time::sleep(clamped).await;
            let _ = tokio::task::spawn_blocking(move || clear_if_generation(epoch, seq)).await;
        });
    } else {
        std::thread::spawn(move || {
            std::thread::sleep(clamped);
            clear_if_generation(epoch, seq);
        });
    }
    Ok(())
}

/// Immediately clears the clipboard if our latest ephemeral secret is still on it
/// (used by `panic_lock_all`, app exit, and `HostAction::ClipboardClearEphemeral`).
pub(crate) fn clear_ephemeral_now() {
    let seq = TRACKER.lock().unwrap_or_else(PoisonError::into_inner).invalidate();
    if let Some(expected_seq) = seq {
        let _ = win32_ffi::clipboard_clear_if_seq(expected_seq);
    }
}

fn clear_if_generation(epoch: u64, expected_seq: u32) {
    let should_clear = TRACKER.lock().unwrap_or_else(PoisonError::into_inner).take_if_matching(epoch, expected_seq);
    if should_clear { let _ = win32_ffi::clipboard_clear_if_seq(expected_seq); }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    fn minimal_png() -> Vec<u8> {
        let mut png = PNG_SIGNATURE.to_vec();
        png.extend_from_slice(&13u32.to_be_bytes());
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&[0u8; 17]);
        png.extend_from_slice(&[0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82]);
        png
    }

    #[test]
    fn sanitize_clipboard_png_truncates_padding_and_rejects_corrupt() {
        let clean = minimal_png();
        let mut padded = clean.clone();
        padded.extend_from_slice(&[0u8; 48]);
        assert_eq!(sanitize_clipboard_png(&padded), Some(clean.as_slice()));
        assert_eq!(sanitize_clipboard_png(b"not a png"), None);
        assert_eq!(sanitize_clipboard_png(&clean[..clean.len() - 1]), None);
        let mut bad_iend = clean[..clean.len() - 12].to_vec();
        bad_iend.extend_from_slice(&1u32.to_be_bytes());
        bad_iend.extend_from_slice(b"IEND");
        bad_iend.extend_from_slice(&[0u8; 5]);
        assert_eq!(sanitize_clipboard_png(&bad_iend), None);
    }

    #[test]
    fn dib_to_bmp_bytes_wraps_valid_dib_and_rejects_malformed() {
        let mut dib = vec![0u8; 40 + 16 + 4];
        dib[0..4].copy_from_slice(&40u32.to_le_bytes());
        dib[4..8].copy_from_slice(&1i32.to_le_bytes());
        dib[8..12].copy_from_slice(&(-1i32).to_le_bytes());
        dib[12..14].copy_from_slice(&1u16.to_le_bytes());
        dib[14..16].copy_from_slice(&32u16.to_le_bytes());
        dib[16..20].copy_from_slice(&BI_BITFIELDS.to_le_bytes());
        let bmp = dib_to_bmp_bytes(&dib).expect("valid 32-bit BI_BITFIELDS DIB");
        assert_eq!(&bmp[0..2], b"BM");
        assert_eq!(u32::from_le_bytes([bmp[2], bmp[3], bmp[4], bmp[5]]), 14 + 60);
        assert_eq!(u32::from_le_bytes([bmp[10], bmp[11], bmp[12], bmp[13]]), 14 + 40 + 12);
        assert_eq!(&bmp[14..], dib.as_slice());
        for comp in [0u32, 1, 2, 3, 6] {
            let mut ok = dib.clone();
            ok[16..20].copy_from_slice(&comp.to_le_bytes());
            assert!(dib_to_bmp_bytes(&ok).is_some(), "compression {comp} should pass");
        }
        let with_patch = |off: usize, bytes: &[u8]| {
            let mut b = dib.clone();
            b[off..off + bytes.len()].copy_from_slice(bytes);
            b
        };
        for p in [0u16, 2] { assert_eq!(dib_to_bmp_bytes(&with_patch(12, &p.to_le_bytes())), None); }
        for h in [0i32, i32::MIN] { assert_eq!(dib_to_bmp_bytes(&with_patch(8, &h.to_le_bytes())), None); }
        for c in [4u32, 5, 99] { assert_eq!(dib_to_bmp_bytes(&with_patch(16, &c.to_le_bytes())), None); }
        assert_eq!(dib_to_bmp_bytes(&[0u8; 20]), None);
        assert_eq!(dib_to_bmp_bytes(&[0u8; 40]), None);
    }

    #[test]
    fn tracker_invalidates_stale_ephemeral_generations() {
        let mut t = EphemeralTracker::default();
        let g1 = t.record_ephemeral(42);
        let g2 = t.record_ephemeral(43);
        assert!(!t.take_if_matching(g1, 42));
        assert!(t.take_if_matching(g2, 43));
        let g3 = t.record_ephemeral(99);
        assert_eq!(t.invalidate(), Some(99));
        assert!(!t.take_if_matching(g3, 99));
    }

    #[test]
    fn save_clipboard_image_writes_prunes_and_clears_tmp_paste() {
        let dir = tempfile::tempdir().expect("tempdir");
        let png = save_clipboard_image(dir.path(), &minimal_png(), "png").expect("save png");
        let bmp = save_clipboard_image(dir.path(), b"BM1234", "bmp").expect("save bmp");
        let keep = dir.path().join("other.txt");
        std::fs::write(&keep, b"keep").expect("write keep");
        assert!(png.is_file() && bmp.is_file());
        clear_tmp_paste_in(dir.path());
        assert!(!png.exists() && !bmp.exists() && keep.is_file());

        let stale = save_clipboard_image(dir.path(), b"BM", "bmp").expect("save stale");
        prune_stale_tmp_files(dir.path(), SystemTime::now() + TMP_PASTE_MAX_AGE + Duration::from_secs(10));
        assert!(!stale.exists() && keep.is_file());
    }

    #[test]
    fn clipboard_utf8_russian_and_ephemeral_clear() {
        let sample = "Привет мир 🔐 anclav UTF-8";
        let seq = win32_ffi::clipboard_write_utf8(sample, true).expect("clipboard write");
        assert_eq!(read_utf8().expect("clipboard read"), sample);
        win32_ffi::clipboard_clear_if_seq(seq);
        assert!(read_utf8().expect("clipboard read after clear").is_empty());
    }
}
