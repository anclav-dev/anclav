//! Install path validation, normalization, auto-append (`\anclav`), and disk space checks.

use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anclav_win_host::{check_path_and_ancestors_safe, system_windows_root, validate_win_path_lexical};

use crate::ops::MANIFEST_FILE;
use crate::state::PathCheck;
use crate::win32;

const DESKTOP_EXE: &str = "anclav-desktop.exe";
static WRITE_PROBE_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DirState {
    Missing,
    Empty,
    ExistingAnclav,
    NonEmptyOther,
    NotADir,
}

#[derive(Debug, Clone)]
struct SystemRoots {
    system_root: String,
    program_files: Vec<String>,
    user_profile: Option<String>,
    user_data_dir: Option<String>,
}

impl SystemRoots {
    fn from_env() -> Self {
        let sys = canonical_win_lexical(&system_windows_root().to_string_lossy())
            .unwrap_or_else(|| r"C:\Windows".to_owned());
        let mut pf = vec![r"C:\Program Files".to_owned(), r"C:\Program Files (x86)".to_owned()];
        for var in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"] {
            if let Ok(val) = std::env::var(var)
                && let Some(norm) = canonical_win_lexical(&val)
                && !pf.iter().any(|existing| existing.eq_ignore_ascii_case(&norm))
            {
                pf.push(norm);
            }
        }
        let user_profile = std::env::var("USERPROFILE")
            .ok()
            .and_then(|v| canonical_win_lexical(&v));
        let user_data_dir = win32::local_app_data_dir()
            .map(|d| d.join("anclav").to_string_lossy().into_owned())
            .or_else(|| std::env::var("LOCALAPPDATA").ok().map(|v| format!("{v}\\anclav")))
            .and_then(|v| canonical_win_lexical(&v));
        Self { system_root: sys, program_files: pf, user_profile, user_data_dir }
    }
}

/// Validates and normalizes `raw` for live UI feedback, including drive letter, writability, and free space.
pub fn inspect_install_path(raw: &str, installed_dir: Option<&str>, required_bytes: u64) -> PathCheck {
    let roots = SystemRoots::from_env();
    match normalize_with_probe(raw, installed_dir, &roots, probe_dir_fs, true) {
        Ok((norm, auto_appended)) => {
            let drive = extract_drive(&norm);
            let existing = nearest_existing_ancestor(&norm);
            #[cfg(windows)]
            if existing.is_none() {
                return invalid_check(norm, drive, None, required_bytes, "invalid_path", auto_appended);
            }
            let free_bytes = existing.as_deref().and_then(win32::disk_free_bytes);
            if let Some(dir) = existing.as_deref() {
                if fs::symlink_metadata(dir).is_ok_and(|m| !m.is_dir()) {
                    return invalid_check(norm, drive, free_bytes, required_bytes, "invalid_path", auto_appended);
                }
                if check_dir_writable(dir).is_err() {
                    return invalid_check(norm, drive, free_bytes, required_bytes, "not_writable", auto_appended);
                }
            }
            if let Some(free) = free_bytes && free < required_bytes {
                return invalid_check(norm, drive, Some(free), required_bytes, "insufficient_space", auto_appended);
            }
            PathCheck { normalized: norm, drive, free_bytes, required_bytes, valid: true, error_code: None, auto_appended }
        }
        Err((code, normalized, auto_appended)) => {
            let drive = extract_drive(&normalized);
            invalid_check(normalized, drive, None, required_bytes, code, auto_appended)
        }
    }
}

/// Validates and normalizes `raw`, auto-appending `\anclav` for non-empty non-anclav folders.
pub fn normalize_install_path(raw: &str, installed_dir: Option<&str>) -> Result<(PathBuf, bool), String> {
    let roots = SystemRoots::from_env();
    let (norm, auto_appended) =
        normalize_with_probe(raw, installed_dir, &roots, probe_dir_fs, true)
            .map_err(|(code, _, _)| code.to_owned())?;
    Ok((PathBuf::from(norm), auto_appended))
}

/// Verifies the nearest existing ancestor of `target` is writable by creating a transient probe file.
pub(crate) fn check_dir_writable(target: &Path) -> Result<(), String> {
    let target_str = target.to_string_lossy();
    let probe_dir = nearest_existing_ancestor(&target_str)
        .or_else(|| target.ancestors().find(|a| fs::symlink_metadata(a).is_ok()).map(Path::to_path_buf));
    let Some(dir) = probe_dir else {
        return Err("not_writable".into());
    };
    let seq = WRITE_PROBE_SEQ.fetch_add(1, Ordering::Relaxed);
    let probe = dir.join(format!(".anclav-write-test-{}-{seq}", std::process::id()));
    match OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(file) => {
            drop(file);
            let _ = fs::remove_file(&probe);
            Ok(())
        }
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => Err("not_writable".into()),
        Err(e) => Err(format!("not_writable: {e}")),
    }
}

/// Case- and separator-insensitive comparison for two Windows install paths.
pub(crate) fn same_install_path(a: &str, b: &Path) -> bool {
    let b_str = b.to_string_lossy();
    match (canonical_win_lexical(a), canonical_win_lexical(&b_str)) {
        (Some(na), Some(nb)) => na.to_lowercase() == nb.to_lowercase(),
        _ => a.trim().to_lowercase() == b_str.trim().to_lowercase(),
    }
}

fn normalize_with_probe<F>(
    raw: &str,
    installed_dir: Option<&str>,
    roots: &SystemRoots,
    probe: F,
    check_reparse: bool,
) -> Result<(String, bool), (&'static str, String, bool)>
where
    F: Fn(&Path) -> Result<DirState, &'static str>,
{
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(("empty_path", String::new(), false));
    }
    if validate_win_path_lexical(Path::new(trimmed)).is_err() {
        return Err(("invalid_path", trimmed.to_owned(), false));
    }
    let Some(mut norm) = canonical_win_lexical(trimmed) else {
        return Err(("invalid_path", trimmed.to_owned(), false));
    };
    let installed_norm = installed_dir.and_then(canonical_win_lexical);
    if is_forbidden_system_path(&norm, installed_norm.as_deref(), roots) {
        return Err(("system_path", norm, false));
    }

    let mut auto_appended = false;
    let matches_installed = installed_norm
        .as_deref()
        .is_some_and(|inst| inst.to_lowercase() == norm.to_lowercase());
    let ends_with_anclav = last_win_segment(&norm).is_some_and(|s| s.eq_ignore_ascii_case("anclav"));

    match probe(Path::new(&norm)) {
        Ok(DirState::NotADir) => return Err(("invalid_path", norm, false)),
        Ok(DirState::NonEmptyOther) if !matches_installed && !ends_with_anclav => {
            norm = format!("{norm}\\anclav");
            auto_appended = true;
            if validate_win_path_lexical(Path::new(&norm)).is_err() {
                return Err(("invalid_path", norm, true));
            }
            if is_forbidden_system_path(&norm, installed_norm.as_deref(), roots) {
                return Err(("system_path", norm, true));
            }
            match probe(Path::new(&norm)) {
                Ok(DirState::NotADir) => return Err(("invalid_path", norm, true)),
                Err(code) => return Err((code, norm, true)),
                Ok(_) => {}
            }
        }
        Ok(_) => {}
        Err(code) => return Err((code, norm, false)),
    }

    if check_reparse && check_path_and_ancestors_safe(Path::new(&norm)).is_err() {
        return Err(("reparse_blocked", norm, auto_appended));
    }
    Ok((norm, auto_appended))
}

fn canonical_win_lexical(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let body = trimmed.strip_prefix(r"\\?\").unwrap_or(trimmed);
    let b = body.as_bytes();
    if b.len() < 3 || !b[0].is_ascii_alphabetic() || b[1] != b':' || !matches!(b[2], b'\\' | b'/') {
        return None;
    }
    let drive = (b[0] as char).to_ascii_uppercase();
    let segs: Vec<&str> = body[3..]
        .split(['\\', '/'])
        .filter(|s| !s.is_empty())
        .collect();
    if segs.is_empty() {
        Some(format!("{drive}:\\"))
    } else {
        Some(format!("{drive}:\\{}", segs.join("\\")))
    }
}

fn is_forbidden_system_path(norm: &str, installed_norm: Option<&str>, roots: &SystemRoots) -> bool {
    if norm.len() <= 3 {
        return true;
    }
    if equals_or_child(norm, &roots.system_root) {
        return true;
    }
    if roots.program_files.iter().any(|pf| equals_or_child(norm, pf)) {
        return true;
    }
    if roots.user_profile.as_deref().is_some_and(|up| norm.to_lowercase() == up.to_lowercase()) {
        return true;
    }
    if roots.user_data_dir.as_deref().is_some_and(|dd| equals_or_child(norm, dd)) {
        let legacy_in_place = installed_norm.is_some_and(|inst| inst.to_lowercase() == norm.to_lowercase());
        if !legacy_in_place {
            return true;
        }
    }
    false
}

fn equals_or_child(path: &str, base: &str) -> bool {
    let (p_lo, b_lo) = (path.to_lowercase(), base.to_lowercase());
    p_lo == b_lo || (p_lo.starts_with(&b_lo) && p_lo.as_bytes().get(b_lo.len()) == Some(&b'\\'))
}

fn last_win_segment(norm: &str) -> Option<&str> {
    norm.rsplit('\\').next().filter(|s| !s.is_empty() && !s.ends_with(':'))
}

fn extract_drive(norm: &str) -> Option<String> {
    let b = norm.as_bytes();
    (b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':')
        .then(|| format!("{}:", (b[0] as char).to_ascii_uppercase()))
}

fn nearest_existing_ancestor(norm: &str) -> Option<PathBuf> {
    let mut cur = norm.to_owned();
    loop {
        if fs::symlink_metadata(&cur).is_ok() {
            return Some(PathBuf::from(cur));
        }
        if cur.len() <= 3 {
            return None;
        }
        match cur.rfind('\\') {
            Some(idx) if idx <= 2 => cur.truncate(idx + 1),
            Some(idx) => cur.truncate(idx),
            None => return None,
        }
    }
}

fn probe_dir_fs(path: &Path) -> Result<DirState, &'static str> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err("reparse_blocked");
            }
            if !meta.is_dir() {
                return Ok(DirState::NotADir);
            }
            if path.join(DESKTOP_EXE).is_file() || path.join(MANIFEST_FILE).is_file() {
                return Ok(DirState::ExistingAnclav);
            }
            let mut entries = match fs::read_dir(path) {
                Ok(rd) => rd,
                Err(e) if e.kind() == io::ErrorKind::PermissionDenied => return Err("not_writable"),
                Err(_) => return Err("invalid_path"),
            };
            if entries.next().is_some() {
                Ok(DirState::NonEmptyOther)
            } else {
                Ok(DirState::Empty)
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(DirState::Missing),
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => Err("not_writable"),
        Err(_) => Ok(DirState::Missing),
    }
}

fn invalid_check(
    normalized: String,
    drive: Option<String>,
    free_bytes: Option<u64>,
    required_bytes: u64,
    code: &'static str,
    auto_appended: bool,
) -> PathCheck {
    PathCheck { normalized, drive, free_bytes, required_bytes, valid: false, error_code: Some(code.to_owned()), auto_appended }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
#[path = "paths_tests.rs"]
mod tests;
