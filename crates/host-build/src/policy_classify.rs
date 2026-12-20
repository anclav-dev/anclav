//! `Script-Gated` path classification and normalization ([ADR 0030]).

/// Exact lowercased filenames that can execute commands or steer a host build.
const EXACT_SCRIPT_FILENAMES: &[&str] = &[
    "build.rs",
    "cargo.toml",
    "package.swift",
    "project.swift",
    "workspace.swift",
    "project.yml",
    "package.json",
    ".npmrc",
    ".yarnrc",
    ".yarnrc.yml",
    ".pnpmfile.cjs",
    "pnpmfile.js",
    "pnpm-workspace.yaml",
    "makefile",
    "gnumakefile",
    "bsdmakefile",
    "cmakelists.txt",
    "procfile",
    "justfile",
    ".justfile",
    "rakefile",
    "podfile",
    "gemfile",
    "fastfile",
    "tauri.conf.json",
    "rust-toolchain",
    "rust-toolchain.toml",
    "build.gradle",
    "build.gradle.kts",
    "settings.gradle",
    "settings.gradle.kts",
    "meson.build",
    "build.ninja",
    "workspace",
    "workspace.bazel",
    "module.bazel",
    "build",
    "build.bazel",
    ".envrc",
    "pyproject.toml",
    "setup.py",
    "setup.cfg",
    "conftest.py",
];

/// Lowercased filename prefixes for JS/TS build and test runner configs.
const CONFIG_PREFIXES: &[&str] = &[
    "vite.config.",
    "webpack.config.",
    "rollup.config.",
    "esbuild.config.",
    "next.config.",
    "postcss.config.",
    "tailwind.config.",
    "babel.config.",
    "vitest.config.",
    "jest.config.",
    "eslint.config.",
    "tsup.config.",
];

/// Lowercased file extensions that denote build scripts or build configuration.
const SCRIPT_EXTENSIONS: &[&str] = &[
    "pbxproj",
    "xcconfig",
    "xcscheme",
    "xcworkspacedata",
    "mk",
    "cmake",
    "sh",
    "bash",
    "zsh",
    "command",
    "fish",
    "bzl",
];

/// Normalizes a relative path for deterministic APFS-compatible matching:
/// replaces `\` with `/`, strips leading `./` or `/`, and drops empty segments.
pub fn normalize_relative_path(rel_path: &str) -> String {
    let slashed = rel_path.replace('\\', "/");
    let mut parts = Vec::new();
    for raw in slashed.split('/') {
        if raw.is_empty() || raw == "." {
            continue;
        }
        parts.push(raw);
    }
    parts.join("/")
}

/// Returns `true` if `rel_path` names a build-affecting script, manifest, or hook.
///
/// Matching is path-normalized and ASCII case-insensitive so APFS case variants
/// (`BUILD.RS`, `Makefile`, `Package.SWIFT`, `.CARGO/CONFIG.TOML`) are caught.
pub fn is_build_script(rel_path: &str) -> bool {
    let normalized = normalize_relative_path(rel_path);
    if normalized.is_empty() {
        return false;
    }
    let lower = normalized.to_ascii_lowercase();
    let segments: Vec<&str> = lower.split('/').collect();
    let Some(&file_name) = segments.last() else {
        return false;
    };

    if EXACT_SCRIPT_FILENAMES.contains(&file_name)
        || CONFIG_PREFIXES.iter().any(|p| file_name.starts_with(p))
        || is_tsconfig_or_tauri_variant(file_name)
    {
        return true;
    }

    // Match `.cargo/config` and `.cargo/config.*` at any depth.
    if segments.len() >= 2
        && segments[segments.len() - 2] == ".cargo"
        && (file_name == "config" || file_name.starts_with("config."))
    {
        return true;
    }

    // Any binary/shim under `node_modules/.bin/` executes during npm/pnpm scripts.
    if segments.windows(2).any(|w| w == ["node_modules", ".bin"]) && segments.len() >= 3 {
        return true;
    }

    if let Some((_, ext)) = file_name.rsplit_once('.')
        && SCRIPT_EXTENSIONS.contains(&ext)
    {
        return true;
    }

    false
}

fn is_tsconfig_or_tauri_variant(file_name: &str) -> bool {
    let is_json = std::path::Path::new(file_name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"));
    let is_tsconfig = file_name == "tsconfig.json" || (file_name.starts_with("tsconfig.") && is_json);
    let is_tauri = file_name.starts_with("tauri.") && file_name.ends_with(".conf.json");
    is_tsconfig || is_tauri
}

/// Returns `true` if lowercased `path_lc` lies strictly under lowercased `dir_lc`
/// (or anywhere non-empty when `dir_lc` is `""`, representing the project root).
pub(crate) fn is_under_dir(path_lc: &str, dir_lc: &str) -> bool {
    if dir_lc.is_empty() {
        return !path_lc.is_empty();
    }
    path_lc
        .strip_prefix(dir_lc)
        .is_some_and(|rest| rest.starts_with('/'))
}

pub(crate) fn verify_contained_path(
    canonical_root: &std::path::Path,
    path: &std::path::Path,
) -> Result<std::path::PathBuf, crate::error::HostBuildError> {
    let resolved = std::fs::canonicalize(path).map_err(|_| crate::error::HostBuildError::SymlinkEscape {
        link: path.to_path_buf(),
        target: std::fs::read_link(path).unwrap_or_else(|_| path.to_path_buf()),
    })?;
    if !resolved.starts_with(canonical_root) {
        let target = std::fs::read_link(path).unwrap_or(resolved);
        return Err(crate::error::HostBuildError::SymlinkEscape {
            link: path.to_path_buf(),
            target,
        });
    }
    Ok(resolved)
}

pub(crate) fn hash_all_in_dir(
    root: &std::path::Path,
    dir: &std::path::Path,
    depth: usize,
    seen: &mut std::collections::BTreeSet<(u64, u64)>,
    scripts: &mut std::collections::BTreeMap<String, String>,
) -> Result<(), crate::error::HostBuildError> {
    use std::os::unix::fs::MetadataExt;
    if depth > crate::policy::MAX_DIR_DEPTH {
        return Err(crate::error::HostBuildError::InvalidPath {
            path: dir.to_path_buf(),
            reason: "project directory nesting exceeds maximum depth",
        });
    }
    let is_root_dir = dir == root || std::fs::canonicalize(dir).ok().as_deref() == Some(root);
    let entries: Vec<std::fs::DirEntry> = std::fs::read_dir(dir)
        .map_err(|e| crate::error::HostBuildError::io("read proc-macro source dir", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| crate::error::HostBuildError::io("read proc-macro entry", e))?;
    for entry in entries {
        let path = entry.path();
        let meta = std::fs::symlink_metadata(&path)
            .map_err(|e| crate::error::HostBuildError::io("stat proc-macro entry", e))?;
        let name_lc = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if meta.file_type().is_dir() {
            if (is_root_dir && crate::policy::is_top_level_skipped_dir(&name_lc))
                || name_lc == "node_modules"
            {
                continue;
            }
            if seen.insert((meta.dev(), meta.ino())) {
                hash_all_in_dir(root, &path, depth + 1, seen, scripts)?;
            }
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .map_err(|_| crate::error::HostBuildError::InvalidPath {
                path: path.clone(),
                reason: "proc-macro source escaped project root",
            })?;
        let normalized = normalize_relative_path(&rel.to_string_lossy());
        if meta.file_type().is_symlink()
            && let Ok(resolved) = std::fs::canonicalize(&path)
        {
            if !resolved.starts_with(root) {
                let target = std::fs::read_link(&path).unwrap_or(resolved);
                return Err(crate::error::HostBuildError::SymlinkEscape { link: path, target });
            }
            if let Ok(resolved_rel) = resolved.strip_prefix(root)
                && crate::policy::path_enters_skipped_dir(&resolved_rel.to_string_lossy())
            {
                return Err(crate::error::HostBuildError::InvalidPath {
                    path,
                    reason: "proc-macro symlink enters a skipped directory",
                });
            }
            if let Ok(target_meta) = std::fs::metadata(&resolved)
                && target_meta.is_dir()
            {
                scripts.insert(
                    normalized,
                    crate::policy_hash::hash_disk_entry(root, &path, &meta)?,
                );
                if seen.insert((target_meta.dev(), target_meta.ino())) {
                    hash_all_in_dir(root, &path, depth + 1, seen, scripts)?;
                }
                continue;
            }
        }
        scripts.insert(
            normalized,
            crate::policy_hash::hash_disk_entry(root, &path, &meta)?,
        );
    }
    Ok(())
}

pub(crate) fn record_cargo_extras(
    normalized: &str,
    path: &std::path::Path,
    max_bytes: u64,
    custom_builds: &mut std::collections::BTreeSet<String>,
    proc_macro_dirs: &mut std::collections::BTreeSet<String>,
    proc_macro_files: &mut std::collections::BTreeSet<String>,
) -> Result<(), crate::error::HostBuildError> {
    use std::io::Read;
    let file = crate::policy_hash::open_regular_nofollow(path, "open Cargo.toml for build field")?;
    let mut raw = Vec::new();
    file.take(max_bytes + 1)
        .read_to_end(&mut raw)
        .map_err(|e| crate::error::HostBuildError::io("read Cargo.toml for build field", e))?;
    if raw.len() as u64 > max_bytes {
        return Err(crate::error::HostBuildError::InvalidPath {
            path: normalized.into(),
            reason: "Cargo.toml exceeds maximum parse size",
        });
    }
    let buf = String::from_utf8(raw).map_err(|_| crate::error::HostBuildError::InvalidPath {
        path: normalized.into(),
        reason: "Cargo.toml is not valid UTF-8",
    })?;
    if let Some(custom) = crate::policy_cargo::extract_cargo_custom_build(normalized, &buf)? {
        custom_builds.insert(custom);
    }
    if let Some(pm) = crate::policy_cargo::extract_cargo_proc_macro(normalized, &buf)? {
        if let Some(lib_path) = pm.lib_path {
            let lib_parent = lib_path.rsplit_once('/').map_or("", |(parent, _)| parent);
            let crate_lc = pm.crate_dir.to_ascii_lowercase();
            let parent_lc = lib_parent.to_ascii_lowercase();
            if parent_lc != crate_lc && !is_under_dir(&parent_lc, &crate_lc) {
                proc_macro_dirs.insert(lib_parent.to_owned());
            }
            proc_macro_files.insert(lib_path);
        }
        proc_macro_dirs.insert(pm.crate_dir);
    }
    Ok(())
}

#[cfg(test)]
mod classify_extra_tests {
    use super::*;
    use crate::policy::{TrustDecision, evaluate_directory, evaluate_entries};
    use crate::policy_cargo::{ProcMacroTarget, extract_cargo_proc_macro};

    #[test]
    fn classifies_python_build_files_and_proc_macro_sources() {
        for f in [
            "pyproject.toml",
            "setup.py",
            "setup.cfg",
            "conftest.py",
            "pkg/Conftest.PY",
        ] {
            assert!(is_build_script(f), "expected build script: {f}");
        }
        let toml = "[package]\nname = \"m\"\n[lib]\nproc-macro = true\n";
        assert_eq!(
            extract_cargo_proc_macro("crates/m/Cargo.toml", toml).unwrap(),
            Some(ProcMacroTarget {
                crate_dir: "crates/m".into(),
                lib_path: None,
            })
        );
        let (snap1, _) = evaluate_entries(
            [("Cargo.toml", toml.as_bytes()), ("src/lib.rs", b"pub fn a() {}")],
            None,
        );
        assert!(snap1.scripts.contains_key("src/lib.rs"));
        let base = snap1.into_baseline();
        let (_, dec) = evaluate_entries(
            [("Cargo.toml", toml.as_bytes()), ("src/lib.rs", b"pub fn b() {}")],
            Some(&base),
        );
        assert!(matches!(dec, TrustDecision::NeedsApproval { .. }));
    }

    #[test]
    fn directory_hashes_proc_macro_src_and_rejects_skipped_or_escaping_custom_build() {
        let dir = tempfile::tempdir().unwrap();
        let proj = dir.path().join("proj");
        std::fs::create_dir_all(proj.join("src")).unwrap();
        std::fs::write(
            proj.join("Cargo.toml"),
            "[package]\nname=\"m\"\n[lib]\nproc-macro = true\n",
        )
        .unwrap();
        std::fs::write(proj.join("src/lib.rs"), "fn a() {}\n").unwrap();
        let (snap, _) = evaluate_directory(&proj, None).unwrap();
        assert!(snap.scripts.contains_key("src/lib.rs"));

        let bad_proj = dir.path().join("bad");
        std::fs::create_dir_all(bad_proj.join("target")).unwrap();
        std::fs::write(
            bad_proj.join("Cargo.toml"),
            "[package]\nname=\"b\"\nbuild = \"target/evil.rs\"\n",
        )
        .unwrap();
        std::fs::write(bad_proj.join("target/evil.rs"), "fn main() {}\n").unwrap();
        assert!(evaluate_directory(&bad_proj, None).is_err());

        let esc_proj = dir.path().join("esc");
        let outside = dir.path().join("outside.rs");
        std::fs::create_dir_all(esc_proj.join("scripts")).unwrap();
        std::fs::write(&outside, "fn main() {}\n").unwrap();
        std::os::unix::fs::symlink(&outside, esc_proj.join("scripts/build.rs")).unwrap();
        std::fs::write(
            esc_proj.join("Cargo.toml"),
            "[package]\nname=\"e\"\nbuild = \"scripts/build.rs\"\n",
        )
        .unwrap();
        assert!(evaluate_directory(&esc_proj, None).is_err());
    }
}
