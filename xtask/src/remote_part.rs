//! `cargo xtask remote-part`: the servers' remote parts (ADR 0019, Phase 2)
//! from what the builder made (`image/builder/run-builder.sh remote` writes
//! `build/image/remote/<arch>/` with `anclav-vmm`, `libkrun.so.1` and
//! `anclav-remote`, built against Debian 12's glibc). Each architecture's
//! files are scanned for this computer's values, named with this version and
//! packed into `build/remote/anclav-remote-<version>-<arch>.tar.gz`; the
//! manifest `build/remote/parts.json` gives each tarball's sha256, which the
//! app checks before an upload and the server after it.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::scan::{Markers, scan_for_host_values};

/// The architectures as the app names them, and the builder's folders.
const ARCHES: &[&str] = &["arm64", "x86_64"];
/// What a remote part holds besides its `VERSION`.
const FILES: &[&str] = &["anclav-vmm", "libkrun.so.1", "anclav-remote"];
const FROM: &str = "build/image/remote";
const TO: &str = "build/remote";

/// The workspace's version and the commit: two builds of one commit are one
/// version, so a server is not sent the same part again.
fn version(root: &Path) -> Result<String> {
    let out = Command::new("git")
        .args(["rev-parse", "--short=10", "HEAD"])
        .current_dir(root)
        .output()?;
    let commit = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if commit.is_empty() {
        bail!("no git commit to name the remote part with");
    }
    Ok(format!("{}+{commit}", env!("CARGO_PKG_VERSION")))
}

pub fn sha256(path: &Path) -> Result<String> {
    let out = Command::new("shasum").args(["-a", "256"]).arg(path).output()?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.split_whitespace()
        .next()
        .map(str::to_owned)
        .filter(|s| s.len() == 64)
        .context("shasum gave no digest")
}

pub fn build(root: &Path) -> Result<Vec<String>> {
    let version = version(root)?;
    let to = root.join(TO);
    fs::create_dir_all(&to)?;
    let mut entries = Vec::new();
    let mut problems = Vec::new();
    for arch in ARCHES {
        let from = root.join(FROM).join(arch);
        if !from.join(FILES[0]).exists() {
            eprintln!(
                "no {arch} build in {} (run-builder.sh remote): skipped",
                from.display()
            );
            continue;
        }
        let stage = to.join(format!("stage-{arch}"));
        let _ = fs::remove_dir_all(&stage);
        fs::create_dir_all(&stage)?;
        for file in FILES {
            fs::copy(from.join(file), stage.join(file)).with_context(|| format!("{arch}: {file}"))?;
        }
        fs::write(stage.join("VERSION"), format!("{version}\n"))?;
        let files: Vec<_> = FILES.iter().map(|f| stage.join(f)).collect();
        problems.extend(scan_for_host_values(&files, Markers::ServerPart)?);
        let name = format!("anclav-remote-{version}-{arch}.tar.gz");
        let tarball = to.join(&name);
        // No AppleDouble `._*` entries for the files' extended attributes (macOS
        // tar adds them; `com.apple.provenance` is on any file a tool fetched).
        let packed = Command::new("tar")
            .env("COPYFILE_DISABLE", "1")
            .args([
                "--uid", "0", "--gid", "0", "--uname", "root", "--gname", "root", "-czf",
            ])
            .arg(&tarball)
            .arg("-C")
            .arg(&stage)
            .arg("VERSION")
            .args(FILES)
            .status()?;
        if !packed.success() {
            bail!("packing the {arch} part failed");
        }
        fs::remove_dir_all(&stage)?;
        entries.push(format!(
            r#"{{"arch":"{arch}","version":"{version}","file":"{name}","sha256":"{}"}}"#,
            sha256(&tarball)?
        ));
        eprintln!("packed {}", tarball.display());
    }
    if entries.is_empty() {
        bail!("no remote part was built: run image/builder/run-builder.sh remote first");
    }
    let mut manifest = String::from("{\"parts\":[");
    let _ = write!(manifest, "{}", entries.join(","));
    manifest.push_str("]}\n");
    if problems.is_empty() {
        fs::write(to.join("parts.json"), manifest)?;
    }
    Ok(problems)
}
