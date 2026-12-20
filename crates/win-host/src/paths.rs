//! Strict lexical path translation between Windows host paths (`C:\...`)
//! and WSL2 automount paths (`/mnt/c/...`).
//!
//! Translation is purely lexical: callers accessing the filesystem must still
//! reject symlinks and NTFS junctions separately.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PathMapError {
    #[error("path contains embedded NUL or ASCII control character")]
    ControlChar,
    #[error("path must be an absolute Windows drive path (e.g. C:\\folder)")]
    NotWindowsDrivePath,
    #[error("UNC network paths are not supported")]
    UncUnsupported,
    #[error("path must not contain parent-directory ('..') segments")]
    TraversalRejected,
    #[error("path segment is invalid or reserved on Windows")]
    InvalidSegment,
    #[error("WSL path is outside /mnt/<lowercase-drive>")]
    OutsideWslMount,
}

/// Lexically translates an absolute Windows drive path (`C:\Users\dev\app` or
/// `\\?\C:\...`) into a WSL2 mount path (`/mnt/c/Users/dev/app`).
pub fn windows_to_wsl(input: &str) -> Result<String, PathMapError> {
    reject_control_chars(input)?;
    let stripped = if let Some(rest) = input.strip_prefix(r"\\?\") {
        if rest.get(..4).is_some_and(|p| p.eq_ignore_ascii_case("unc\\")) {
            return Err(PathMapError::UncUnsupported);
        }
        rest
    } else if input.starts_with(r"\\") || input.starts_with("//") {
        return Err(PathMapError::UncUnsupported);
    } else {
        input
    };

    let bytes = stripped.as_bytes();
    if bytes.len() < 3 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' {
        return Err(PathMapError::NotWindowsDrivePath);
    }
    if bytes[2] != b'\\' && bytes[2] != b'/' {
        return Err(PathMapError::NotWindowsDrivePath);
    }

    let drive = (bytes[0] as char).to_ascii_lowercase();
    let rest = &stripped[3..];
    let mut out = format!("/mnt/{drive}");

    for seg in rest.split(['\\', '/']) {
        if seg.is_empty() || seg == "." {
            continue;
        }
        validate_segment(seg)?;
        out.push('/');
        out.push_str(seg);
    }
    Ok(out)
}

/// Lexically translates a WSL2 automount path (`/mnt/c/Users/dev/app`) back into
/// a Windows drive path (`C:\Users\dev\app`).
pub fn wsl_to_windows(input: &str) -> Result<String, PathMapError> {
    reject_control_chars(input)?;
    let Some(after_mnt) = input.strip_prefix("/mnt/") else {
        return Err(PathMapError::OutsideWslMount);
    };
    let mut parts = after_mnt.split('/');
    let Some(drive_part) = parts.next() else {
        return Err(PathMapError::OutsideWslMount);
    };
    let drive_bytes = drive_part.as_bytes();
    if drive_bytes.len() != 1 || !drive_bytes[0].is_ascii_lowercase() {
        return Err(PathMapError::OutsideWslMount);
    }
    let drive = (drive_bytes[0] as char).to_ascii_uppercase();
    let mut segments = Vec::new();
    for seg in parts {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg.contains('\\') {
            return Err(PathMapError::InvalidSegment);
        }
        validate_segment(seg)?;
        segments.push(seg);
    }

    if segments.is_empty() {
        Ok(format!("{drive}:\\"))
    } else {
        Ok(format!("{drive}:\\{}", segments.join("\\")))
    }
}

fn reject_control_chars(s: &str) -> Result<(), PathMapError> {
    if s.bytes().any(|b| b < 0x20 || b == 0x7F) {
        return Err(PathMapError::ControlChar);
    }
    Ok(())
}

fn validate_segment(seg: &str) -> Result<(), PathMapError> {
    if seg == ".." {
        return Err(PathMapError::TraversalRejected);
    }
    if seg.contains([':', '*', '?', '"', '<', '>', '|'])
        || seg.ends_with('.')
        || seg.ends_with(' ')
    {
        return Err(PathMapError::InvalidSegment);
    }
    if is_windows_reserved_name(seg) {
        return Err(PathMapError::InvalidSegment);
    }
    Ok(())
}

/// Purely lexical Windows path guard (ZERO syscalls) rejecting empty/NUL inputs,
/// `\\.\` / `//./` device namespace paths, UNC / leading double-separator paths,
/// non-drive `\\?\` extended paths, relative/drive-relative paths, NTFS alternate
/// data streams / colons, wildcards, and dot or trailing-dot/space segments.
pub fn validate_win_path_lexical(path: &Path) -> Result<(), String> {
    let raw = path.as_os_str().as_encoded_bytes();
    if raw.is_empty() || raw.iter().any(|&b| b < 0x20 || b == 0x7F) {
        return Err("invalid empty or control-char path".into());
    }
    if raw.starts_with(br"\\.\") || raw.starts_with(b"//./") {
        return Err("Win32 device namespace paths are not allowed".into());
    }
    if !raw.starts_with(br"\\?\")
        && matches!(raw.first().copied(), Some(b'\\' | b'/'))
        && matches!(raw.get(1).copied(), Some(b'\\' | b'/'))
    {
        return Err("UNC network paths are not allowed".into());
    }
    if raw.starts_with(br"\\?\") && raw[4..].contains(&b'/') {
        return Err("extended \\\\?\\ paths must not contain forward slashes".into());
    }
    let had_trailing_sep = matches!(raw.last().copied(), Some(b'\\' | b'/'));
    let mut end = raw.len();
    while end > 0 && matches!(raw[end - 1], b'\\' | b'/') {
        end -= 1;
    }
    if end == 0 {
        return Err("invalid empty or slash-only path".into());
    }
    let trimmed = &raw[..end];
    let body = trimmed.strip_prefix(br"\\?\").unwrap_or(trimmed);
    if body.is_empty() {
        return Err("invalid extended path prefix".into());
    }
    let is_drive_prefix = body.len() >= 2 && body[0].is_ascii_alphabetic() && body[1] == b':';
    if !is_drive_prefix {
        return Err("path must be an absolute Windows drive path".into());
    }
    if body.len() == 2 {
        return if had_trailing_sep {
            Ok(())
        } else {
            Err("drive-relative paths are not allowed".into())
        };
    }
    if !matches!(body[2], b'\\' | b'/') {
        return Err("drive-relative paths are not allowed".into());
    }
    let tail = &body[2..];
    if tail.contains(&b':') {
        return Err("NTFS alternate data streams and colons are not allowed in path".into());
    }
    if tail.iter().any(|&b| matches!(b, b'*' | b'?' | b'<' | b'>' | b'"' | b'|')) {
        return Err("wildcard or illegal characters are not allowed in path".into());
    }
    if tail
        .split(|&b| b == b'\\' || b == b'/')
        .filter(|seg| !seg.is_empty())
        .any(|seg| {
            matches!(seg.last().copied(), Some(b'.' | b' '))
                || seg
                    .split(|&b| b == b'.')
                    .next()
                    .and_then(|stem| std::str::from_utf8(stem).ok())
                    .is_some_and(is_windows_reserved_name)
        })
    {
        return Err("dot, trailing-space, or reserved DOS device path segments are not allowed".into());
    }
    Ok(())
}

/// Strips trailing path separators (`\` / `/`) from non-root paths so Windows
/// `symlink_metadata` / `CreateFileW(FILE_FLAG_OPEN_REPARSE_POINT)` inspects a
/// directory symlink or NTFS junction itself instead of traversing it.
pub fn strip_non_root_trailing_seps(path: &Path) -> Cow<'_, Path> {
    if path.parent().is_some()
        && path
            .as_os_str()
            .as_encoded_bytes()
            .last()
            .is_some_and(|&b| b == b'\\' || b == b'/')
    {
        return Cow::Owned(path.components().collect::<PathBuf>());
    }
    Cow::Borrowed(path)
}

/// Resolves the validated Windows system directory (`%SystemRoot%`), falling back to
/// `C:\Windows` whenever `SystemRoot` is unset or fails [`validate_win_path_lexical`].
pub fn system_windows_root() -> PathBuf {
    std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .filter(|p| validate_win_path_lexical(p).is_ok())
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
}

/// Platform-aware lexical host path guard (ZERO syscalls). On Windows enforces
/// [`validate_win_path_lexical`]; on non-Windows rejects empty, NUL, and leading
/// double-separator UNC/device prefixes while permitting Unix temp paths in tests.
pub(crate) fn reject_host_path_lexical(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        validate_win_path_lexical(path)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let bytes = path.as_os_str().as_encoded_bytes();
        if bytes.is_empty() || bytes.contains(&0) {
            return Err("invalid empty or NUL path".into());
        }
        let is_extended_drive = bytes.len() >= 7
            && bytes.starts_with(br"\\?\")
            && bytes[4].is_ascii_alphabetic()
            && bytes[5] == b':'
            && matches!(bytes[6], b'\\' | b'/');
        if !is_extended_drive
            && bytes.len() >= 2
            && matches!(bytes[0], b'\\' | b'/')
            && matches!(bytes[1], b'\\' | b'/')
        {
            return Err("UNC or device paths are not allowed".into());
        }
        Ok(())
    }
}

/// Rejects legacy DOS device names (`CON`, `PRN`, `AUX`, `NUL`, `CONIN$`,
/// `CONOUT$`, `COM1`-`COM9`, `LPT1`-`LPT9`), with or without trailing spaces
/// before an extension (e.g. `NUL.txt`, `NUL .txt`).
fn is_windows_reserved_name(seg: &str) -> bool {
    let stem = seg.split('.').next().unwrap_or(seg).trim_end_matches(' ');
    if stem.eq_ignore_ascii_case("CON")
        || stem.eq_ignore_ascii_case("PRN")
        || stem.eq_ignore_ascii_case("AUX")
        || stem.eq_ignore_ascii_case("NUL")
        || stem.eq_ignore_ascii_case("CONIN$")
        || stem.eq_ignore_ascii_case("CONOUT$")
    {
        return true;
    }
    let b = stem.as_bytes();
    if b.len() == 4 && matches!(b[3], b'1'..=b'9') {
        let prefix = &stem[..3];
        return prefix.eq_ignore_ascii_case("COM") || prefix.eq_ignore_ascii_case("LPT");
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_reserved_dos_names_with_spaces_console_handles_and_mixed_case_unc() {
        for (path, err) in [
            (r"C:\tmp\NUL .txt", PathMapError::InvalidSegment),
            (r"C:\tmp\COM1 .bin", PathMapError::InvalidSegment),
            (r"C:\tmp\CONIN$", PathMapError::InvalidSegment),
            (r"C:\tmp\conout$.log", PathMapError::InvalidSegment),
            (r"C:\tmp\CONIN$ .txt", PathMapError::InvalidSegment),
            (r"\\?\Unc\server\share", PathMapError::UncUnsupported),
            (r"\\?\uNc\server\share", PathMapError::UncUnsupported),
        ] {
            assert_eq!(windows_to_wsl(path), Err(err), "path={path}");
        }
        assert_eq!(wsl_to_windows("/mnt/c/tmp/NUL .txt"), Err(PathMapError::InvalidSegment));
        assert_eq!(wsl_to_windows("/mnt/c/tmp/CONIN$"), Err(PathMapError::InvalidSegment));
        assert_eq!(wsl_to_windows("/mnt/c/tmp/conout$.log"), Err(PathMapError::InvalidSegment));
        for bad in [r"C:\tmp\a*b", r"C:\tmp\a?b", r#"C:\tmp\a"b"#, r"C:\tmp\a<b", r"C:\tmp\a|b"] {
            assert_eq!(windows_to_wsl(bad), Err(PathMapError::InvalidSegment), "path={bad}");
        }
        assert!(validate_win_path_lexical(Path::new(r"C:\Users\dev\.wslconfig")).is_ok());
        assert!(validate_win_path_lexical(Path::new(r"\\?\C:\Users\dev\vault.key")).is_ok());
        for bad in [
            "", r"\\server\share\x", "//server/share/x", r"\\.\pipe\x", r"\\?\UNC\s\x",
            "C:", r"C:rel", r"relative\path", r"\root\rel", r"C:\a\file:ads", r"C:\a\b*c",
            r"C:\a\b<c", r"C:\a\b>c", r#"C:\a\b"c"#, r"C:\a\b|c", r"\\?\C:/Users/dev",
            r"\\?\C:/", r"\\?\C:\Users\dev/", r"\\?\C:\Users\dev///",
            r"C:\a\junc\.", r"C:\a\junc.", r"C:\a\junc ", r"C:\a\CON", r"C:\a\NUL.txt",
            r"C:\a\COM1 .bin", "C:\\a\\bad\nline",
        ] {
            assert!(validate_win_path_lexical(Path::new(bad)).is_err(), "lexical must reject {bad:?}");
        }
    }
}
