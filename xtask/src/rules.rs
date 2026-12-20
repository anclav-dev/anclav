//! Project architecture rules: crate dependency directions, `unsafe` locations,
//! and source file line budgets (docs/ARCHITECTURE.md, docs/ENGINEERING.md).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use serde_json::Value;

/// Which of our crates each crate may depend on. Composition roots may use any.
const ALLOWED: &[(&str, &[&str])] = &[
    ("anclav-domain", &[]),
    ("anclav-guest-protocol", &["anclav-domain"]),
    ("anclav-vmm-protocol", &["anclav-guest-protocol", "anclav-domain"]),
    ("anclav-app", &["anclav-domain"]),
    // A running VMM through its run folder, here or forwarded from a server.
    (
        "anclav-vmm-client",
        &[
            "anclav-app",
            "anclav-domain",
            "anclav-vmm-protocol",
            "anclav-guest-protocol",
        ],
    ),
    (
        "anclav-runtime-krun",
        &[
            "anclav-app",
            "anclav-domain",
            "anclav-vmm-protocol",
            "anclav-guest-protocol",
            "anclav-vmm-client",
        ],
    ),
    (
        "anclav-store-fs",
        &["anclav-app", "anclav-domain", "anclav-host-program"],
    ),
    // The servers over ssh; a route uses the exits' proxy clients.
    (
        "anclav-remote",
        &[
            "anclav-app",
            "anclav-domain",
            "anclav-host-bridge",
            "anclav-host-program",
            "anclav-net",
            "anclav-sync",
            "anclav-vmm-protocol",
            "anclav-vmm-client",
        ],
    ),
    (
        "anclav-ssh",
        &["anclav-app", "anclav-domain", "anclav-host-program"],
    ),
    // The helper in a server's remote part. Its Direct VPS daemon (ADR 0032) stands in
    // for the VMM and the guest agent, so it speaks their protocols and serves sync.
    (
        "anclav-remote-helper",
        &[
            "anclav-domain",
            "anclav-guest-protocol",
            "anclav-vmm-protocol",
            "anclav-sync",
            "anclav-proc-detail",
            "anclav-accounts",
        ],
    ),
    // Whether an exit lets the agents through, asked with the exits' clients.
    ("anclav-reach", &["anclav-app", "anclav-domain", "anclav-net"]),
    (
        "anclav-vmm",
        &[
            "anclav-vmm-protocol",
            "anclav-guest-protocol",
            "anclav-domain",
            "anclav-net",
            "anclav-sync",
            "anclav-host-build",
            "anclav-host-bridge",
        ],
    ),
    // The host side of the guest's network; knows nothing of profiles or VMs.
    ("anclav-net", &["anclav-domain", "anclav-host-program"]),
    // The host's own programs from absolute folders only; knows nothing of ours.
    ("anclav-host-program", &[]),
    // The image's releases: their manifest, signature and download (ADR 0027).
    (
        "anclav-release",
        &["anclav-app", "anclav-domain", "anclav-host-program"],
    ),
    // Project sync, both sides; knows nothing of profiles or VMs. The host's git
    // is found where the host's programs are.
    ("anclav-sync", &["anclav-domain", "anclav-host-program"]),
    // Sandboxed macOS host build bridge engine (ADR 0030); knows nothing of profiles or VMs.
    ("anclav-host-build", &[]),
    // Transport-agnostic computer-tools bridge (ADR 0038): permission gate, asks, runs,
    // and OS cage dispatch; shared by `anclav-vmm` and `anclav-remote`.
    (
        "anclav-host-bridge",
        &[
            "anclav-domain",
            "anclav-guest-protocol",
            "anclav-vmm-protocol",
            "anclav-host-build",
        ],
    ),
    // A Linux machine's numbers per process (ADR 0024), read the same way by
    // the guest agent and the Direct VPS helper; knows nothing of profiles or VMs.
    ("anclav-proc-detail", &["anclav-domain"]),
    // Harness account inspection, sign-out, and slot management (ADR 0010 / 0037),
    // shared by the guest agent and the Direct VPS helper; pure Rust over $HOME.
    ("anclav-accounts", &["anclav-domain"]),
    (
        "anclav-guest-agent",
        &[
            "anclav-guest-protocol",
            "anclav-domain",
            "anclav-sync",
            "anclav-proc-detail",
            "anclav-accounts",
        ],
    ),
    // Framed stdio multiplexer between the Windows shell and WSL2 anclav-daemon.
    ("anclav-win-bridge", &[]),
    // Windows host adapter for the WSL2 engine (distro lifecycle, 9p watcher, DPAPI key, loopback bridges).
    ("anclav-win-host", &["anclav-win-bridge"]),
    // Thin Windows CLI shim (`anclav.exe`) forwarding into the WSL2 anclav-engine.
    ("anclav-win-cli-shim", &["anclav-win-host"]),
    // Custom dark Windows installer and uninstaller (`anclav-setup.exe`).
    ("anclav-win-setup", &["anclav-win-host"]),
];
const COMPOSITION_ROOTS: &[&str] = &["anclav-cli", "anclav-desktop", "xtask"];
/// The only files allowed to contain `unsafe` (ADR 0014).
const UNSAFE_ALLOWED: &[&str] = &[
    "crates/vmm/src/krun.rs",
    "crates/runtime-krun/src/proc_usage.rs",
    "apps/desktop/src/macos_swipe.rs",
    "apps/desktop/src/win_app/win32_ffi.rs",
    "apps/desktop/src/win_app/win32_fs.rs",
    "crates/win-cli-shim/src/dpapi.rs",
    "crates/win-setup/src/win32.rs",
];
const MAX_LINES: usize = 400;
const SOURCE_DIRS: &[&str] = &["crates", "xtask", "apps"];

pub(crate) fn check_deps(root: &Path) -> Result<Vec<String>> {
    let out = Command::new("cargo")
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .current_dir(root)
        .output()?;
    let meta: Value = serde_json::from_slice(&out.stdout).context("cargo metadata")?;
    let allowed: BTreeMap<&str, &[&str]> = ALLOWED.iter().copied().collect();
    let ours: Vec<String> = meta["packages"]
        .as_array()
        .context("packages")?
        .iter()
        .filter_map(|p| p["name"].as_str().map(str::to_owned))
        .collect();
    let mut problems = Vec::new();
    for pkg in meta["packages"].as_array().context("packages")? {
        let name = pkg["name"].as_str().unwrap_or_default();
        if COMPOSITION_ROOTS.contains(&name) {
            continue;
        }
        let Some(rule) = allowed.get(name) else {
            problems.push(format!(
                "{name}: not listed in xtask ALLOWED (add it with its layer)"
            ));
            continue;
        };
        for dep in pkg["dependencies"].as_array().into_iter().flatten() {
            let dep_name = dep["name"].as_str().unwrap_or_default();
            // A crate may use itself with test features in its own tests.
            if dep_name == name {
                continue;
            }
            if ours.iter().any(|o| o == dep_name) && !rule.contains(&dep_name) {
                problems.push(format!("{name} must not depend on {dep_name}"));
            }
        }
    }
    Ok(problems)
}

fn rust_files(root: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let p = e.path();
            let name = e.file_name();
            if p.is_dir() {
                if name != "target" && name != "gen" && name != "node_modules" {
                    walk(&p, out);
                }
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    let mut out = Vec::new();
    for d in SOURCE_DIRS {
        walk(&root.join(d), &mut out);
    }
    out.sort();
    out
}

fn relative(root: &Path, p: &Path) -> String {
    p.strip_prefix(root).unwrap_or(p).to_string_lossy().into_owned()
}

pub(crate) fn check_unsafe(root: &Path) -> Result<Vec<String>> {
    let mut problems = Vec::new();
    for f in rust_files(root) {
        let rel = relative(root, &f);
        if UNSAFE_ALLOWED.contains(&rel.as_str()) || rel.starts_with("xtask/") {
            continue;
        }
        let text = fs::read_to_string(&f)?;
        for (i, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or_default();
            if code.contains("unsafe ") || code.contains("unsafe_code") {
                problems.push(format!(
                    "{rel}:{}: unsafe outside {}",
                    i + 1,
                    UNSAFE_ALLOWED.join(", ")
                ));
            }
        }
    }
    Ok(problems)
}

pub(crate) fn check_size(root: &Path) -> Result<Vec<String>> {
    let mut problems = Vec::new();
    for f in rust_files(root) {
        let lines = fs::read_to_string(&f)?.lines().count();
        if lines > MAX_LINES {
            problems.push(format!(
                "{}: {lines} lines (budget {MAX_LINES})",
                relative(root, &f)
            ));
        }
    }
    Ok(problems)
}
