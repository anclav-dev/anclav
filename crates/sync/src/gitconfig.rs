//! Git config values as the Mac's git reads them, and the paths they name: a hook
//! folder, an include, the files a command runs ([`crate::hostgit`] asks for them).

use std::path::{Component, Path, PathBuf};

use crate::names::fold;

/// One config value, with the file it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Setting {
    pub origin: Option<PathBuf>,
    /// Section and name lower-case, subsection as written.
    pub key: String,
    pub value: String,
}

/// `origin NUL key LF value NUL`, as `git config --show-origin --null` writes it.
pub(crate) fn parse_answer(text: &str) -> Vec<Setting> {
    let fields: Vec<&str> = text.split('\0').collect();
    fields
        .chunks(2)
        .filter_map(|pair| {
            let [origin, entry] = pair else { return None };
            let (key, value) = entry.split_once('\n').unwrap_or((entry, ""));
            Some(Setting {
                origin: origin.strip_prefix("file:").map(PathBuf::from),
                key: key.to_owned(),
                value: value.to_owned(),
            })
        })
        .collect()
}

/// A config file read directly (no includes followed), for when no git is found:
/// a git bundled in an app still reads the repository's own file.
pub(crate) fn parse_file(path: &Path) -> Vec<Setting> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut section = String::new();
    let mut values = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if let Some(header) = t.strip_prefix('[').and_then(|h| h.split_once(']')).map(|h| h.0) {
            section = match header.split_once(char::is_whitespace) {
                Some((name, sub)) => {
                    format!("{}.{}", name.to_ascii_lowercase(), sub.trim().trim_matches('"'))
                }
                None => header.to_ascii_lowercase(),
            };
            continue;
        }
        if t.starts_with(['#', ';']) || t.is_empty() {
            continue;
        }
        let (name, value) = t.split_once('=').unwrap_or((t, ""));
        values.push(Setting {
            origin: Some(path.to_owned()),
            key: format!("{section}.{}", name.trim().to_ascii_lowercase()),
            value: value.trim().trim_matches('"').to_owned(),
        });
    }
    values
}

/// `include.path` and `includeIf.<condition>.path`: relative to the file they are in.
pub(crate) fn is_include(key: &str) -> bool {
    let first = key.split('.').next();
    matches!(first, Some("include" | "includeif")) && key.rsplit('.').next() == Some("path")
}

/// The paths a value names, as written: a hook folder, the files of a command.
pub(crate) fn named_paths(key: &str, value: &str) -> Vec<String> {
    let is_bool = matches!(
        value.to_ascii_lowercase().as_str(),
        "" | "true" | "false" | "yes" | "no" | "on" | "off" | "1" | "0"
    );
    if key == "core.worktree" || is_bool {
        return Vec::new();
    }
    if key == "core.hookspath" || is_include(key) {
        let mut paths = vec![value.to_owned()];
        // husky 9: `.husky/_` runs the hooks in `.husky`.
        if let Some(parent) = value.trim_end_matches('/').strip_suffix("/_") {
            paths.push(parent.to_owned());
        }
        return paths;
    }
    // A command: every word that looks like a file (has a folder or an extension).
    value
        .trim_start_matches('!')
        .split(|c: char| c.is_whitespace() || matches!(c, ';' | '&' | '|' | '(' | ')'))
        .map(|w| w.rsplit_once('=').map_or(w, |(_, v)| v))
        .map(|w| w.trim_matches(['"', '\'']))
        .filter(|w| !w.is_empty() && !w.starts_with('-') && !w.contains(['$', '%']))
        .filter(|w| w.contains('/') || w.starts_with('~') || w.trim_start_matches('.').contains('.'))
        .map(str::to_owned)
        .collect()
}

/// The host user's home directory: `$HOME` when set and non-empty, or the OS
/// user database via [`std::env::home_dir`] when `HOME` is unset (e.g. after
/// `env_clear()`). An explicitly empty `HOME=""` returns `None`.
pub(crate) fn user_home() -> Option<PathBuf> {
    match std::env::var_os("HOME") {
        Some(v) if v.is_empty() => None,
        Some(v) => Some(PathBuf::from(v)),
        None => std::env::home_dir().filter(|p| p.is_absolute()),
    }
}

/// `path` as git reads it from `base`: `~` and `~/` are the home folder, `.` and `..`
/// resolved (`None`: another user's home, or no home resolved).
pub(crate) fn expand(base: &Path, path: &str) -> Option<PathBuf> {
    let full = if path == "~" {
        user_home()?
    } else if let Some(rest) = path.strip_prefix("~/") {
        user_home()?.join(rest)
    } else if path.starts_with('~') {
        return None;
    } else {
        base.join(path)
    };
    let mut clean = PathBuf::new();
    for c in full.components() {
        match c {
            Component::ParentDir => {
                clean.pop();
            }
            Component::CurDir => {}
            c => clean.push(c),
        }
    }
    Some(clean)
}

/// `path` (as written, from `base`) relative to `project` and folded, when inside it.
pub(crate) fn inside(project: &Path, base: &Path, path: &str) -> Option<String> {
    let clean = expand(base, path)?;
    let canonical = project.canonicalize().ok();
    let rel = [Some(project.to_owned()), canonical]
        .into_iter()
        .flatten()
        .find_map(|p| clean.strip_prefix(&p).ok().map(Path::to_owned))?;
    let names: Vec<String> = rel.iter().map(|n| fold(&n.to_string_lossy())).collect();
    (!names.is_empty()).then(|| names.join("/"))
}
