//! Linux clipboard file-URI (`text/uri-list`) and image (`image/png`,
//! `image/jpeg`) reader for explicit Paste in the Files panel.
//!
//! Uses `wl-paste` on Wayland and `xclip` on X11, matching `clipboard.rs`.
//! Zero `unsafe`.

use std::collections::HashSet;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use crate::clipboard_files::{ClipboardPayload, ImageFormat};

const MAX_CLIPBOARD_IMAGE_BYTES: usize = 64 * 1024 * 1024;
const MAX_URI_LIST_BYTES: usize = 2 * 1024 * 1024;

#[derive(Clone, Copy)]
enum Backend {
    Wayland,
    X11,
}

fn active_backends() -> Vec<Backend> {
    let mut backends = Vec::with_capacity(2);
    if std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty()) {
        backends.push(Backend::Wayland);
    }
    if std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty()) {
        backends.push(Backend::X11);
    }
    if backends.is_empty() {
        backends.push(Backend::Wayland);
        backends.push(Backend::X11);
    }
    backends
}

fn list_mime_types(backend: Backend) -> Option<Vec<String>> {
    let out = match backend {
        Backend::Wayland => Command::new("wl-paste")
            .arg("--list-types")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?,
        Backend::X11 => Command::new("xclip")
            .args(["-selection", "clipboard", "-t", "TARGETS", "-o"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?,
    };
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    Some(
        text.lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect(),
    )
}

fn read_mime_bytes(backend: Backend, mime: &str, max_bytes: usize) -> Option<Vec<u8>> {
    let out = match backend {
        Backend::Wayland => Command::new("wl-paste")
            .args(["--no-newline", "--type", mime])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?,
        Backend::X11 => Command::new("xclip")
            .args(["-selection", "clipboard", "-t", mime, "-o"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?,
    };
    if !out.status.success() || out.stdout.is_empty() || out.stdout.len() > max_bytes {
        return None;
    }
    Some(out.stdout)
}

/// Parses an RFC 2483 `text/uri-list` payload into unique local file paths.
pub(crate) fn parse_uri_list(raw: &str) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut paths = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some(rest) = trimmed.strip_prefix("file://") else {
            continue;
        };
        let path_part = if let Some(after_local) = rest.strip_prefix("localhost/") {
            format!("/{after_local}")
        } else if rest.starts_with('/') {
            rest.to_owned()
        } else {
            continue;
        };
        let Some(decoded) = percent_decode_path(&path_part) else {
            continue;
        };
        let path = PathBuf::from(decoded);
        if path.is_absolute() && seen.insert(path.clone()) {
            paths.push(path);
        }
    }
    paths
}

fn percent_decode_path(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = hex_nibble(bytes[i + 1])?;
            let lo = hex_nibble(bytes[i + 2])?;
            let decoded = (hi << 4) | lo;
            if decoded == 0 {
                return None;
            }
            out.push(decoded);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

const fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Reads copied files or raw clipboard image bytes on Linux (Wayland / X11).
pub(crate) fn read_linux() -> ClipboardPayload {
    for backend in active_backends() {
        let Some(types) = list_mime_types(backend) else {
            continue;
        };
        if types.iter().any(|t| t == "text/uri-list")
            && let Some(raw) = read_mime_bytes(backend, "text/uri-list", MAX_URI_LIST_BYTES)
        {
            let paths = parse_uri_list(&String::from_utf8_lossy(&raw));
            if !paths.is_empty() {
                return ClipboardPayload::Files(paths);
            }
        }
        for (mime, format) in [("image/png", ImageFormat::Png), ("image/jpeg", ImageFormat::Jpeg)] {
            if types.iter().any(|t| t == mime)
                && let Some(bytes) = read_mime_bytes(backend, mime, MAX_CLIPBOARD_IMAGE_BYTES)
            {
                return ClipboardPayload::Image { bytes, format };
            }
        }
        return ClipboardPayload::Empty;
    }
    ClipboardPayload::Empty
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_uri_list_decodes_local_files_and_ignores_comments_and_remote_uris() {
        let raw = "# comment\r\nfile:///tmp/my%20file.txt\r\nfile://localhost/tmp/photo%201.png\nhttps://example.com/a\nfile:///tmp/my%20file.txt\nfile://otherhost/share/x\n";
        assert_eq!(
            parse_uri_list(raw),
            vec![
                PathBuf::from("/tmp/my file.txt"),
                PathBuf::from("/tmp/photo 1.png"),
            ]
        );
    }

    #[test]
    fn percent_decode_rejects_nul_and_truncated_escapes() {
        assert_eq!(percent_decode_path("/tmp/a%00b"), None);
        assert_eq!(percent_decode_path("/tmp/a%2"), None);
        assert_eq!(
            percent_decode_path("/tmp/%D0%BF%D1%80%D0%B8%D0%B2%D0%B5%D1%82.png").as_deref(),
            Some("/tmp/привет.png")
        );
    }
}
