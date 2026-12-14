//! What is never synced: build outputs that differ between macOS and Linux, the
//! Mac's own litter, editor caches that hold absolute paths, and our temporary files.

use crate::names::fold;

/// Names ignored at any depth.
pub const DEFAULT_IGNORED: [&str; 19] = [
    ".DS_Store",
    "node_modules",
    "target",
    ".venv",
    "venv",
    "__pycache__",
    ".idea",
    ".Trashes",
    ".next",
    ".nuxt",
    ".svelte-kit",
    ".turbo",
    ".cache",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    ".gradle",
    ".terraform",
    "DerivedData",
];
/// Prefix of a file being received; renamed into place when complete.
pub const TEMP_PREFIX: &str = ".~sync-";

/// Name patterns: an exact name, or `*.ext`, `prefix*`; compared as the Mac compares
/// names (`.IDEA` is `.idea` there).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ignore {
    patterns: Vec<String>,
}

impl Ignore {
    /// The defaults plus a project's own patterns.
    pub fn with(extra: &[String]) -> Self {
        let patterns = DEFAULT_IGNORED
            .iter()
            .copied()
            .chain(extra.iter().map(String::as_str))
            .map(fold)
            .collect();
        Self { patterns }
    }

    /// Whether a file or directory with this name is skipped.
    pub fn skips(&self, name: &str) -> bool {
        // AppleDouble files ("._name") carry Mac metadata only.
        if name.starts_with("._") || name.starts_with(TEMP_PREFIX) {
            return true;
        }
        // Most names are lower-case ASCII already: no copy for those.
        let name: std::borrow::Cow<'_, str> = if name.bytes().all(|b| b.is_ascii() && !b.is_ascii_uppercase())
        {
            name.into()
        } else {
            fold(name).into()
        };
        self.patterns.iter().any(|p| matches(p, &name))
    }

    /// Whether any path component of a `/`-separated relative path is skipped.
    pub fn skips_path(&self, path: &str) -> bool {
        path.split('/').any(|part| self.skips(part))
    }
}

fn matches(pattern: &str, name: &str) -> bool {
    match (pattern.strip_prefix('*'), pattern.strip_suffix('*')) {
        (Some(suffix), _) => name.ends_with(suffix),
        (None, Some(prefix)) => name.starts_with(prefix),
        (None, None) => name == pattern,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_project_patterns_are_skipped() {
        let i = Ignore::with(&["*.log".into(), "tmp*".into()]);
        for name in [
            "node_modules",
            ".DS_Store",
            "._foo",
            "app.log",
            "tmpdir",
            ".~sync-x",
            "Node_Modules",
            ".IDEA",
            ".next",
            ".nuxt",
            ".svelte-kit",
            ".turbo",
            ".cache",
            ".pytest_cache",
            ".mypy_cache",
            ".ruff_cache",
            "venv",
            ".gradle",
            ".terraform",
            "DerivedData",
        ] {
            assert!(i.skips(name), "{name}");
        }
        for name in [
            "src",
            ".git",
            ".env",
            "logs",
            "Cargo.toml",
            "my-target",
            "build",
            "BUILD",
            "out",
            "dist",
        ] {
            assert!(!i.skips(name), "{name}");
        }
    }
}
