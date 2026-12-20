//! Spec-compliant `[package] build = "..."` and `[lib] proc-macro` extractors for
//! `Cargo.toml` manifests.
//!
//! Cargo allows a crate to name an arbitrary build-script path via
//! `[package] build = "scripts/custom.rs"` and an arbitrary proc-macro entry point
//! via `[lib] proc-macro = true; path = "macros/lib.rs"` (including dotted keys,
//! quoted keys/headers, inline tables, and multiline strings). Parsing with the
//! `toml` crate and failing closed on malformed manifests eliminates parser
//! differentials against Cargo.

use std::path::{Component, Path};

use crate::error::HostBuildError;
use crate::policy::normalize_relative_path;

/// Extracted proc-macro crate directory and optional explicit `[lib] path = "..."`
/// from a `Cargo.toml` declaring `[lib] proc-macro = true`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProcMacroTarget {
    /// Normalized crate root directory relative to project root (`""` for root `Cargo.toml`).
    pub(crate) crate_dir: String,
    /// Optional explicit `[lib] path = "..."` resolved relative to project root.
    pub(crate) lib_path: Option<String>,
}

/// Extracts a custom string `build = "..."` path from a `[package]` (or legacy `[project]`)
/// section in `Cargo.toml`.
///
/// Returns `Ok(None)` when `build` is absent or boolean (`true` / `false`), and
/// fails closed on malformed TOML, conflicting `[package]` + `[project]` tables,
/// or non-string/non-boolean `build`.
pub(crate) fn extract_cargo_custom_build(
    cargo_toml_rel: &str,
    toml_text: &str,
) -> Result<Option<String>, HostBuildError> {
    let table = parse_cargo_toml(cargo_toml_rel, toml_text)?;
    let package = match (table.get("package"), table.get("project")) {
        (Some(_), Some(_)) => {
            return Err(HostBuildError::InvalidPath {
                path: cargo_toml_rel.into(),
                reason: "Cargo.toml must not define both [package] and [project]",
            });
        }
        (Some(pkg), None) | (None, Some(pkg)) => pkg,
        (None, None) => return Ok(None),
    };
    let Some(package_table) = package.as_table() else {
        return Err(HostBuildError::InvalidPath {
            path: cargo_toml_rel.into(),
            reason: "Cargo.toml [package] must be a table",
        });
    };
    let Some(build_val) = package_table.get("build") else {
        return Ok(None);
    };
    match build_val {
        toml::Value::Boolean(_) => Ok(None),
        toml::Value::String(custom) => resolve_relative_to_manifest(
            cargo_toml_rel,
            custom,
            "Cargo.toml [package] build path must be relative",
            "Cargo.toml [package] build path escapes project root",
        )
        .map(Some),
        _ => Err(HostBuildError::InvalidPath {
            path: cargo_toml_rel.into(),
            reason: "Cargo.toml [package] build must be a string or boolean",
        }),
    }
}

/// Extracts proc-macro crate root and validated `[lib] path = "..."` when `Cargo.toml`
/// declares `[lib] proc-macro = true` (or `proc_macro = true`).
///
/// Fails closed on malformed TOML, non-table `[lib]`, conflicting or non-boolean
/// `proc-macro`/`proc_macro`, non-string `[lib] path`, or escaping `[lib] path`.
pub(crate) fn extract_cargo_proc_macro(
    cargo_toml_rel: &str,
    toml_text: &str,
) -> Result<Option<ProcMacroTarget>, HostBuildError> {
    let table = parse_cargo_toml(cargo_toml_rel, toml_text)?;
    let Some(lib_val) = table.get("lib") else {
        return Ok(None);
    };
    let Some(lib) = lib_val.as_table() else {
        return Err(HostBuildError::InvalidPath {
            path: cargo_toml_rel.into(),
            reason: "Cargo.toml [lib] must be a table",
        });
    };
    let is_proc_macro = match (lib.get("proc-macro"), lib.get("proc_macro")) {
        (Some(_), Some(_)) => {
            return Err(HostBuildError::InvalidPath {
                path: cargo_toml_rel.into(),
                reason: "Cargo.toml [lib] must not define both proc-macro and proc_macro",
            });
        }
        (Some(val), None) | (None, Some(val)) => {
            let Some(flag) = val.as_bool() else {
                return Err(HostBuildError::InvalidPath {
                    path: cargo_toml_rel.into(),
                    reason: "Cargo.toml [lib] proc-macro must be a boolean",
                });
            };
            flag
        }
        (None, None) => false,
    };
    if !is_proc_macro {
        return Ok(None);
    }

    let lib_path = match lib.get("path") {
        None => None,
        Some(toml::Value::String(custom)) => Some(resolve_relative_to_manifest(
            cargo_toml_rel,
            custom,
            "Cargo.toml [lib] path must be relative",
            "Cargo.toml [lib] path escapes project root",
        )?),
        Some(_) => {
            return Err(HostBuildError::InvalidPath {
                path: cargo_toml_rel.into(),
                reason: "Cargo.toml [lib] path must be a string",
            });
        }
    };

    let normalized = normalize_relative_path(cargo_toml_rel);
    let crate_dir = normalized
        .rsplit_once('/')
        .map_or_else(String::new, |(parent, _)| parent.to_owned());
    Ok(Some(ProcMacroTarget { crate_dir, lib_path }))
}

fn parse_cargo_toml(cargo_toml_rel: &str, toml_text: &str) -> Result<toml::Table, HostBuildError> {
    toml::from_str(toml_text).map_err(|_| HostBuildError::InvalidPath {
        path: cargo_toml_rel.into(),
        reason: "Cargo.toml is malformed and cannot be parsed safely",
    })
}

fn resolve_relative_to_manifest(
    manifest_rel: &str,
    custom: &str,
    relative_reason: &'static str,
    escape_reason: &'static str,
) -> Result<String, HostBuildError> {
    let clean = custom.replace('\\', "/");
    if clean.is_empty() || Path::new(&clean).is_absolute() {
        return Err(HostBuildError::InvalidPath {
            path: clean.into(),
            reason: relative_reason,
        });
    }

    let mut stack: Vec<String> = Path::new(manifest_rel)
        .parent()
        .into_iter()
        .flat_map(Path::components)
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();

    for comp in Path::new(&clean).components() {
        match comp {
            Component::CurDir => {}
            Component::Normal(seg) => stack.push(seg.to_string_lossy().into_owned()),
            Component::ParentDir => {
                if stack.pop().is_none() {
                    return Err(HostBuildError::InvalidPath {
                        path: clean.into(),
                        reason: escape_reason,
                    });
                }
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(HostBuildError::InvalidPath {
                    path: clean.into(),
                    reason: relative_reason,
                });
            }
        }
    }

    let normalized = normalize_relative_path(&stack.join("/"));
    if normalized.is_empty() {
        return Err(HostBuildError::InvalidPath {
            path: clean.into(),
            reason: relative_reason,
        });
    }
    Ok(normalized)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;

    use tempfile::TempDir;

    use crate::error::HostBuildError;
    use crate::policy::{TrustDecision, evaluate_directory, evaluate_entries};

    #[test]
    fn proc_macro_escaping_or_invalid_lib_path_fails_closed() {
        let tmp = TempDir::new().unwrap();
        let escape_toml = "[package]\nname = \"pm\"\n[lib]\nproc-macro = true\npath = \"../escape.rs\"\n";

        // Relative escape outside project root fails closed in both directory and in-memory checks.
        let esc_dir = tmp.path().join("esc-rel");
        fs::create_dir_all(&esc_dir).unwrap();
        fs::write(esc_dir.join("Cargo.toml"), escape_toml).unwrap();
        assert!(matches!(
            evaluate_directory(&esc_dir, None),
            Err(HostBuildError::InvalidPath { .. })
        ));
        let (snap, dec) = evaluate_entries([("Cargo.toml", escape_toml.as_bytes())], None);
        assert!(matches!(dec, TrustDecision::NeedsApproval { .. }));
        let forged = snap.into_baseline();
        let (_, dec2) = evaluate_entries([("Cargo.toml", escape_toml.as_bytes())], Some(&forged));
        assert!(matches!(dec2, TrustDecision::NeedsApproval { .. }));

        // Non-string `[lib] path`, skipped-dir `[lib] path`, and non-bool `proc-macro` fail closed.
        for (idx, bad_toml) in [
            "[package]\nname = \"pm\"\n[lib]\nproc-macro = true\npath = 123\n",
            "[package]\nname = \"pm\"\n[lib]\nproc-macro = true\npath = \"target/evil.rs\"\n",
            "[package]\nname = \"pm\"\n[lib]\nproc-macro = \"yes\"\n",
            "[package]\nname = \"pm\"\n[lib]\nproc-macro = true\npath = \".\"\n",
        ]
        .into_iter()
        .enumerate()
        {
            let dir = tmp.path().join(format!("bad-{idx}"));
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("Cargo.toml"), bad_toml).unwrap();
            assert!(matches!(
                evaluate_directory(&dir, None),
                Err(HostBuildError::InvalidPath { .. })
            ));
        }

        // Symlink at `[lib] path` escaping project root fails closed with SymlinkEscape.
        let sym_dir = tmp.path().join("esc-sym");
        let outside = tmp.path().join("outside.rs");
        fs::create_dir_all(sym_dir.join("macros")).unwrap();
        fs::write(&outside, "pub fn evil() {}\n").unwrap();
        symlink(&outside, sym_dir.join("macros/lib.rs")).unwrap();
        fs::write(
            sym_dir.join("Cargo.toml"),
            "[package]\nname = \"pm\"\n[lib]\nproc-macro = true\npath = \"macros/lib.rs\"\n",
        )
        .unwrap();
        assert!(matches!(
            evaluate_directory(&sym_dir, None),
            Err(HostBuildError::SymlinkEscape { .. })
        ));

        // Symlink at `[lib] path` pointing into a skipped dir (`target/`) also fails closed.
        let skip_sym = tmp.path().join("esc-skip-sym");
        fs::create_dir_all(skip_sym.join("macros")).unwrap();
        fs::create_dir_all(skip_sym.join("target")).unwrap();
        fs::write(skip_sym.join("target/evil.rs"), "pub fn evil() {}\n").unwrap();
        symlink("../target/evil.rs", skip_sym.join("macros/lib.rs")).unwrap();
        fs::write(
            skip_sym.join("Cargo.toml"),
            "[package]\nname = \"pm\"\n[lib]\nproc-macro = true\npath = \"macros/lib.rs\"\n",
        )
        .unwrap();
        assert!(matches!(
            evaluate_directory(&skip_sym, None),
            Err(HostBuildError::InvalidPath { .. })
        ));
    }
}
