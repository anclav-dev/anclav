//! `cargo xtask <command>`: project checks that keep the rules in docs/ENGINEERING.md.
//!
//! - `check`       all of the below, then fmt, clippy and tests (without the desktop app)
//! - `check-staged` the commit hook's: the rule checks and fmt, then clippy and tests of
//!   the crates the commit touches only
//! - `check-desktop` clippy and tests of the Tauri app (`apps/desktop`)
//! - `deps`        dependency directions between our crates (docs/ARCHITECTURE.md)
//! - `unsafe`      `unsafe` only in the libkrun FFI module
//! - `size`        no source file over the line budget
//! - `guest-agent` the guest agent for the image, built so that no host path is in it
//!   (`--remap-path-prefix`), then scanned for host values
//! - `scan [--our-files] <file>…` look for the host's user and home in files that go
//!   into the guest, such as a built image (or our own files with `--our-files`)
//! - `vm-test`     a test build (`--features test-hooks`, in target/vm-test), then the
//!   tests that boot a real VM
//! - `build`       release build of `anclav` and `anclav-vmm`, the VMM signed for the
//!   hypervisor (macOS refuses to create a VM otherwise); checks that `anclav` names
//!   no test hook
//! - `remote-part` the servers' remote parts from the builder's build
//!   (`run-builder.sh remote`): scanned, packed, listed with their sha256 in
//!   `build/remote/parts.json` (`remote_part.rs`)
//! - `bundle-parts` `build`, then the app bundle's extra parts staged in `build/app`
//!   (`tauri build` runs it before bundling; see `bundle.rs`)
//! - `release-key [--out <file>]` the guest image's signing key (`release.rs`)
//! - `release <build/image> <out> [--key-file <file>]` a signed release of a
//!   built image, to upload as it is, pinned in `crates/release/published.json`
//! - `builder-proxy --socket <path> [--pidfile <path>]` minimal host HTTP/CONNECT
//!   proxy over a Unix socket for the image builder VM (`builder_proxy.rs`)

mod app_release;
mod build;
mod builder_proxy;
mod bundle;
mod release;
mod remote_part;
mod rules;
mod scan;
mod staged;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::build::Flavour;
use crate::rules::{check_deps, check_size, check_unsafe};
use crate::scan::{Markers, files_under, scan_for_host_values};

const GUEST_TARGET: &str = "aarch64-unknown-linux-musl";
/// The Tauri app: slow to build, so checked on its own when its files change.
const DESKTOP: &str = "anclav-desktop";

fn main() -> Result<()> {
    let root = workspace_root()?;
    let cmd = std::env::args().nth(1).unwrap_or_else(|| "check".into());
    let report = match cmd.as_str() {
        "deps" => check_deps(&root)?,
        "unsafe" => check_unsafe(&root)?,
        "size" => check_size(&root)?,
        "build" => {
            build::build(&root, Flavour::Release)?;
            Vec::new()
        }
        "bundle-parts" => {
            build::build(&root, Flavour::Release)?;
            bundle::stage(&root)?;
            Vec::new()
        }
        "guest-agent" => guest_agent(&root)?,
        "remote-part" => remote_part::build(&root)?,
        "release-key" | "release" | "sign-app-update" => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            match cmd.as_str() {
                "release" => release::make(&root, &args)?,
                "sign-app-update" => app_release::sign_app_update(&root, &args)?,
                _ => release::key(&root, &args)?,
            }
            Vec::new()
        }
        "scan" => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            let (markers, files) = parse_scan_args(&args);
            scan_for_host_values(&files, markers)?
        }
        "vm-test" => {
            build::build(&root, Flavour::VmTest)?;
            let tests = build::vm_test_cmd(
                &root,
                &[
                    "test",
                    "--profile",
                    build::VM_TEST_PROFILE,
                    "-q",
                    "-p",
                    "anclav-cli",
                    "--test",
                    "vm",
                ],
            )
            .args(["--", "--ignored"])
            .status()?;
            if !tests.success() {
                bail!("the VM tests failed");
            }
            Vec::new()
        }
        "builder-proxy" => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            builder_proxy::run_cli(&args)?;
            Vec::new()
        }
        "check" => check_all(&root)?,
        "check-staged" => staged::check_staged(&root)?,
        "check-desktop" => {
            run(
                &root,
                "cargo",
                &[
                    "clippy",
                    "-p",
                    DESKTOP,
                    "--all-targets",
                    "-q",
                    "--",
                    "-D",
                    "warnings",
                ],
            )?;
            run(&root, "cargo", &["test", "-p", DESKTOP, "-q"])?;
            Vec::new()
        }
        other => bail!("unknown command {other}; see the list at the top of xtask/src/main.rs"),
    };
    if report.is_empty() {
        eprintln!("xtask {cmd}: ok");
        Ok(())
    } else {
        for line in &report {
            eprintln!("  {line}");
        }
        bail!("xtask {cmd}: {} problem(s)", report.len())
    }
}

fn parse_scan_args(args: &[String]) -> (Markers, Vec<PathBuf>) {
    if let Some(rest) = args.strip_prefix(&["--our-files".to_owned()]) {
        (Markers::OurFiles, rest.iter().map(PathBuf::from).collect())
    } else {
        (Markers::WholeImage, args.iter().map(PathBuf::from).collect())
    }
}

fn guest_agent_rustflags(
    home: &str,
    root: &Path,
    cargo_home: Option<&str>,
    rustup_home: Option<&str>,
) -> String {
    let mut flags = format!(
        "--remap-path-prefix={home}=/home/build --remap-path-prefix={}=/build/src",
        root.display()
    );
    if let Some(cargo_home) = cargo_home.filter(|v| !v.is_empty()) {
        flags.push_str(" --remap-path-prefix=");
        flags.push_str(cargo_home);
        flags.push_str("=/cargo");
    }
    if let Some(rustup_home) = rustup_home.filter(|v| !v.is_empty()) {
        flags.push_str(" --remap-path-prefix=");
        flags.push_str(rustup_home);
        flags.push_str("=/rustup");
    }
    flags
}

fn guest_agent_bin(root: &Path, target_dir: Option<&Path>) -> PathBuf {
    let target = target_dir
        .filter(|p| !p.as_os_str().is_empty())
        .map_or_else(|| root.join("target"), |dir| root.join(dir));
    target.join(format!("{GUEST_TARGET}/release/guest-agent"))
}

fn guest_agent(root: &Path) -> Result<Vec<String>> {
    let home = std::env::var("HOME").context("HOME")?;
    let cargo_home = std::env::var("CARGO_HOME").ok();
    let rustup_home = std::env::var("RUSTUP_HOME").ok();
    let flags = guest_agent_rustflags(&home, root, cargo_home.as_deref(), rustup_home.as_deref());
    let status = Command::new("cargo")
        .args([
            "build",
            "--release",
            "-q",
            "-p",
            "anclav-guest-agent",
            "--target",
            GUEST_TARGET,
        ])
        .env("RUSTFLAGS", flags)
        .current_dir(root)
        .status()?;
    if !status.success() {
        bail!("building the guest agent failed");
    }
    let target_dir = std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from);
    let bin = guest_agent_bin(root, target_dir.as_deref());
    eprintln!("built {}", bin.display());
    // The agent, the files laid over the image and the system layer's units (the
    // builder scripts run on the builder and stay out of the image).
    let mut ours = files_under(&root.join("image/rootfs"));
    ours.extend(files_under(&root.join("image/system")));
    ours.push(bin);
    scan_for_host_values(&ours, Markers::OurFiles)
}

/// The dependency directions, `unsafe` and size rules: quick, over the whole tree.
fn check_rules(root: &Path) -> Result<Vec<String>> {
    let mut all = check_deps(root)?;
    all.extend(check_unsafe(root)?);
    all.extend(check_size(root)?);
    Ok(all)
}

/// Rule checks first; fmt, clippy and tests only when they pass.
fn check_all(root: &Path) -> Result<Vec<String>> {
    let all = check_rules(root)?;
    if all.is_empty() {
        run(root, "cargo", &["fmt", "--all", "--check"])?;
        run(
            root,
            "cargo",
            &[
                "clippy",
                "--workspace",
                "--exclude",
                DESKTOP,
                "--all-targets",
                "-q",
                "--",
                "-D",
                "warnings",
            ],
        )?;
        // The agent's real code compiles only for the guest.
        run(
            root,
            "cargo",
            &[
                "clippy",
                "-p",
                "anclav-guest-agent",
                "--target",
                GUEST_TARGET,
                "-q",
                "--",
                "-D",
                "warnings",
            ],
        )?;
        run(
            root,
            "cargo",
            &["test", "--workspace", "--exclude", DESKTOP, "-q"],
        )?;
    }
    Ok(all)
}

/// The workspace the command runs in, found from the current directory: one build
/// of xtask (a shared target dir) serves every checkout of the repo.
fn workspace_root() -> Result<PathBuf> {
    let start = std::env::current_dir()?;
    start
        .ancestors()
        .find(|dir| {
            fs::read_to_string(dir.join("Cargo.toml"))
                .is_ok_and(|toml| toml.lines().any(|l| l.trim() == "[workspace]"))
        })
        .map(Path::to_path_buf)
        .with_context(|| format!("no Cargo workspace above {}", start.display()))
}

fn run(root: &Path, program: &str, args: &[&str]) -> Result<()> {
    let status = Command::new(program).args(args).current_dir(root).status()?;
    if !status.success() {
        bail!("{program} {} failed", args.join(" "));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guest_agent_rustflags_remaps_home_root_cargo_and_rustup() {
        let root = Path::new("/Users/alice/Code/anclav");
        let flags = guest_agent_rustflags(
            "/Users/alice",
            root,
            Some("/Users/alice/anclav-build/cargo"),
            Some("/Users/alice/anclav-build/rustup"),
        );
        assert_eq!(
            flags,
            "--remap-path-prefix=/Users/alice=/home/build \
             --remap-path-prefix=/Users/alice/Code/anclav=/build/src \
             --remap-path-prefix=/Users/alice/anclav-build/cargo=/cargo \
             --remap-path-prefix=/Users/alice/anclav-build/rustup=/rustup"
        );
        let minimal = guest_agent_rustflags("/Users/alice", root, None, Some(""));
        assert_eq!(
            minimal,
            "--remap-path-prefix=/Users/alice=/home/build \
             --remap-path-prefix=/Users/alice/Code/anclav=/build/src"
        );
    }

    #[test]
    fn guest_agent_bin_honors_cargo_target_dir() {
        let root = Path::new("/repo");
        assert_eq!(
            guest_agent_bin(root, None),
            PathBuf::from(format!("/repo/target/{GUEST_TARGET}/release/guest-agent"))
        );
        assert_eq!(
            guest_agent_bin(root, Some(Path::new("/shared/target"))),
            PathBuf::from(format!("/shared/target/{GUEST_TARGET}/release/guest-agent"))
        );
        assert_eq!(
            guest_agent_bin(root, Some(Path::new("custom-target"))),
            PathBuf::from(format!("/repo/custom-target/{GUEST_TARGET}/release/guest-agent"))
        );
    }

    #[test]
    fn parse_scan_args_supports_our_files_flag() {
        let whole = vec!["a.img".to_owned(), "b.img".to_owned()];
        let (m, f) = parse_scan_args(&whole);
        assert!(m == Markers::WholeImage);
        assert_eq!(f, vec![PathBuf::from("a.img"), PathBuf::from("b.img")]);

        let ours = vec!["--our-files".to_owned(), "guest-agent.bin".to_owned()];
        let (m, f) = parse_scan_args(&ours);
        assert!(m == Markers::OurFiles);
        assert_eq!(f, vec![PathBuf::from("guest-agent.bin")]);
    }
}
