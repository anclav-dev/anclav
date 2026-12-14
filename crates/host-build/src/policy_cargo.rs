//! Spec-compliant `[package] build = "..."` extractor for `Cargo.toml` manifests.
//!
//! Cargo allows a crate to name an arbitrary build-script path via
//! `[package] build = "scripts/custom.rs"` (including dotted `package.build`,
//! quoted keys/headers, inline tables, and multiline strings). Parsing with the
//! `toml` crate and failing closed on malformed manifests eliminates parser
//! differentials against Cargo.

use std::path::{Component, Path};

use crate::error::HostBuildError;
use crate::policy::normalize_relative_path;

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
    let table: toml::Table = toml::from_str(toml_text).map_err(|_| HostBuildError::InvalidPath {
        path: cargo_toml_rel.into(),
        reason: "Cargo.toml is malformed and cannot be parsed safely",
    })?;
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
        toml::Value::String(custom) => resolve_relative_to_manifest(cargo_toml_rel, custom).map(Some),
        _ => Err(HostBuildError::InvalidPath {
            path: cargo_toml_rel.into(),
            reason: "Cargo.toml [package] build must be a string or boolean",
        }),
    }
}

fn resolve_relative_to_manifest(manifest_rel: &str, custom: &str) -> Result<String, HostBuildError> {
    let clean = custom.replace('\\', "/");
    if clean.is_empty() || Path::new(&clean).is_absolute() {
        return Err(HostBuildError::InvalidPath {
            path: clean.into(),
            reason: "Cargo.toml [package] build path must be relative",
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
                        reason: "Cargo.toml [package] build path escapes project root",
                    });
                }
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(HostBuildError::InvalidPath {
                    path: clean.into(),
                    reason: "Cargo.toml [package] build path must be relative",
                });
            }
        }
    }

    Ok(normalize_relative_path(&stack.join("/")))
}
