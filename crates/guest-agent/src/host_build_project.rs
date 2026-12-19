//! Which synced project a command run in the machine belongs to: the folder under
//! `~/work/<project>` it runs in (the host build bridge, ADR 0030).

use std::fs;
use std::path::{Component, Path};

/// Infers `<project>` and the relative folder beneath it when `cwd` is under `~/work/<project>`.
pub fn infer_project_and_cwd(cwd: &Path, home: &Path) -> Option<(String, Option<String>)> {
    let work_root = home.join("work");
    if let Some(pair) = project_and_cwd_under_root(cwd, &work_root) {
        return Some(pair);
    }
    let canonical_root = fs::canonicalize(&work_root).ok()?;
    let canonical_cwd = fs::canonicalize(cwd).ok()?;
    project_and_cwd_under_root(&canonical_cwd, &canonical_root)
}

/// Infers `<project>` when `cwd` is `~/work/<project>` or any folder beneath it.
#[cfg(test)]
pub fn infer_project_from_cwd(cwd: &Path, home: &Path) -> Option<String> {
    infer_project_and_cwd(cwd, home).map(|(project, _)| project)
}

pub(crate) fn validate_project_arg(value: &str) -> Result<String, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." || trimmed.contains(['/', '\\', '\0']) {
        return Err("invalid project name".to_owned());
    }
    Ok(trimmed.to_owned())
}

fn project_and_cwd_under_root(cwd: &Path, work_root: &Path) -> Option<(String, Option<String>)> {
    let rel = cwd.strip_prefix(work_root).ok()?;
    let mut comps = rel.components();
    let Component::Normal(first) = comps.next()? else {
        return None;
    };
    let name = validate_project_arg(first.to_str()?).ok()?;
    let mut sub_parts = Vec::new();
    for comp in comps {
        let Component::Normal(seg) = comp else {
            return None;
        };
        let seg = seg.to_str()?;
        if seg.contains(['\\', '\0']) {
            return None;
        }
        sub_parts.push(seg);
    }
    let cwd_rel = (!sub_parts.is_empty()).then(|| sub_parts.join("/"));
    Some((name, cwd_rel))
}
