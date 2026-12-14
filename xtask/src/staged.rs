//! `check-staged`, the commit hook's check: the fast rule checks and fmt over the
//! whole tree, then clippy and tests only for the crates the commit touches. The
//! whole workspace is checked when work is merged (`check`).

use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result};

use crate::{DESKTOP, GUEST_TARGET, check_rules, run};

pub fn check_staged(root: &Path) -> Result<Vec<String>> {
    let findings = check_rules(root)?;
    if !findings.is_empty() {
        return Ok(findings);
    }
    run(root, "cargo", &["fmt", "--all", "--check"])?;
    let packages = staged_packages(root)?;
    if packages.is_empty() {
        return Ok(Vec::new());
    }
    let mut picked: Vec<&str> = Vec::new();
    for p in &packages {
        picked.extend(["-p", p.as_str()]);
    }
    let lint = [
        &["clippy"][..],
        &picked,
        &["--all-targets", "-q", "--", "-D", "warnings"],
    ]
    .concat();
    run(root, "cargo", &lint)?;
    if packages.iter().any(|p| p == "anclav-guest-agent") {
        let guest = [
            "clippy",
            "-p",
            "anclav-guest-agent",
            "--target",
            GUEST_TARGET,
            "-q",
            "--",
            "-D",
            "warnings",
        ];
        run(root, "cargo", &guest)?;
    }
    run(root, "cargo", &[&["test", "-q"][..], &picked].concat())?;
    Ok(Vec::new())
}

/// The packages whose files the commit changes; the desktop app has its own check.
fn staged_packages(root: &Path) -> Result<Vec<String>> {
    let out = Command::new("git")
        .args(["diff", "--cached", "--name-only"])
        .current_dir(root)
        .output()
        .context("git diff --cached")?;
    let mut packages: Vec<String> = Vec::new();
    for file in String::from_utf8_lossy(&out.stdout).lines() {
        let dir = match file.split('/').collect::<Vec<_>>().as_slice() {
            ["crates", name, ..] => format!("crates/{name}"),
            ["xtask", ..] => "xtask".to_owned(),
            _ => continue,
        };
        if let Some(name) = package_name(&root.join(&dir).join("Cargo.toml"))
            && name != DESKTOP
            && !packages.contains(&name)
        {
            packages.push(name);
        }
    }
    Ok(packages)
}

fn package_name(manifest: &Path) -> Option<String> {
    let text = fs::read_to_string(manifest).ok()?;
    text.lines()
        .map(str::trim)
        .find_map(|l| l.strip_prefix("name = \"")?.strip_suffix('"').map(str::to_owned))
}
