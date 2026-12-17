//! Builds of `anclav` and `anclav-vmm`, signed with a stable local dev
//! certificate (`"Anclav Local Dev"`, see `scripts/dev-cert.sh`) when
//! installed, `ANCLAV_SIGN_ID` when set, or ad hoc (`-`) otherwise, with the
//! hypervisor entitlement on `anclav-vmm` (macOS refuses to create a VM
//! otherwise). A release for people (`ANCLAV_RELEASE_SIGN=1` or explicit
//! release signing) refuses `"Anclav Local Dev"` and requires a real
//! Developer ID identity (ADR 0005, ADR 0021).

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Result, bail};

/// Where the VM tests' build goes: with the test-only switches, never in
/// `target/release`, which people run.
pub const VM_TEST_TARGET: &str = "target/vm-test";
/// The Cargo profile of the VM tests (`Cargo.toml`): optimised, without release's LTO.
pub const VM_TEST_PROFILE: &str = "vmtest";
/// Set only for the VM tests' build: `test-hooks` refuses to compile without it.
const TEST_BUILD_CFG: &str = "--cfg anclav_test_build";
/// Explicit code-signing identity override.
const SIGN_ID_ENV: &str = "ANCLAV_SIGN_ID";
/// Set to `1` for distributable release builds: requires a real Developer ID.
const RELEASE_SIGN_ENV: &str = "ANCLAV_RELEASE_SIGN";
/// Local self-signed certificate created once by `scripts/dev-cert.sh`.
pub const DEV_CERT_NAME: &str = "Anclav Local Dev";
/// Ad-hoc code signing fallback when no local dev certificate is installed.
const AD_HOC_SIGN: &str = "-";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flavour {
    /// For people: `target/release`.
    Release,
    /// For `cargo xtask vm-test`: `--features test-hooks`, in [`VM_TEST_TARGET`].
    VmTest,
}

/// Resolves the code-signing identity for `flavour` from the environment and
/// the user's Keychain.
pub fn resolve_sign_identity(flavour: Flavour) -> Result<String> {
    let explicit = std::env::var(SIGN_ID_ENV).ok();
    let release_sign_raw = std::env::var(RELEASE_SIGN_ENV).ok();
    let release_sign = parse_release_sign(release_sign_raw.as_deref())?;
    resolve_identity_with(flavour, explicit.as_deref(), release_sign, || {
        has_signing_identity(DEV_CERT_NAME)
    })
}

/// Fail-closed parser for `ANCLAV_RELEASE_SIGN`: only explicit truthy/falsy
/// values are accepted so typos never silently downgrade a release build.
fn parse_release_sign(val: Option<&str>) -> Result<bool> {
    match val.map(str::trim) {
        None | Some("" | "0" | "false") => Ok(false),
        Some("1" | "true") => Ok(true),
        Some(other) => {
            bail!("{RELEASE_SIGN_ENV} has invalid value {other:?} (expected 1, true, 0, or false)")
        }
    }
}

fn resolve_identity_with(
    flavour: Flavour,
    explicit: Option<&str>,
    release_sign: bool,
    has_dev_cert: impl FnOnce() -> bool,
) -> Result<String> {
    let explicit = explicit.map(str::trim).filter(|s| !s.is_empty());
    if flavour == Flavour::Release && release_sign {
        let Some(id) = explicit else {
            bail!(
                "{RELEASE_SIGN_ENV}=1 requires a Developer ID identity in {SIGN_ID_ENV} \
                 (refusing ad-hoc or {DEV_CERT_NAME:?})"
            );
        };
        if id == DEV_CERT_NAME || id == AD_HOC_SIGN {
            bail!("{RELEASE_SIGN_ENV}=1 refuses {id:?}: set {SIGN_ID_ENV} to a real Developer ID identity");
        }
        return Ok(id.to_owned());
    }
    if let Some(id) = explicit {
        if flavour == Flavour::Release && id == DEV_CERT_NAME {
            bail!(
                "explicit release signing refuses {DEV_CERT_NAME:?}: set {SIGN_ID_ENV} to a real \
                 Developer ID identity, or unset {SIGN_ID_ENV} for local dev builds"
            );
        }
        return Ok(id.to_owned());
    }
    if has_dev_cert() {
        Ok(DEV_CERT_NAME.to_owned())
    } else {
        Ok(AD_HOC_SIGN.to_owned())
    }
}

/// Whether `name` is installed as a valid code-signing identity in Keychain.
fn has_signing_identity(name: &str) -> bool {
    let Ok(out) = Command::new("security")
        .args(["find-identity", "-v", "-p", "codesigning"])
        .output()
    else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let needle = format!("\"{name}\"");
    String::from_utf8_lossy(&out.stdout).contains(&needle)
}

/// Signs `binary` with `identity`, attaching `entitlements` when provided.
///
/// Always with the hardened runtime: without it any program the person runs can
/// inject code into our binaries through `DYLD_INSERT_LIBRARIES` and act as them
/// towards the Keychain. Libraries signed the same way are a dylib's business.
pub fn codesign(binary: &Path, identity: &str, entitlements: Option<&Path>) -> Result<()> {
    let mut cmd = Command::new("codesign");
    cmd.args(["--force", "--options", "runtime", "-s", identity]);
    if let Some(plist) = entitlements {
        cmd.arg("--entitlements").arg(plist);
    }
    let status = cmd.arg(binary).status()?;
    if !status.success() {
        bail!("codesign {} with {identity:?} failed", binary.display());
    }
    Ok(())
}

/// The arguments and environment that build (or test) the VM tests' flavour.
pub fn vm_test_cmd(root: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new("cargo");
    cmd.args(args)
        .args([
            "--features",
            "anclav-cli/test-hooks",
            "--target-dir",
            VM_TEST_TARGET,
        ])
        .env("RUSTFLAGS", TEST_BUILD_CFG)
        .current_dir(root);
    cmd
}

/// Cargo's target directory for builds run in `root`: `CARGO_TARGET_DIR` when set
/// (relative to `root` unless absolute; the Mac mini's build slots set it), else
/// `root/target`.
pub fn target_dir(root: &Path) -> PathBuf {
    target_dir_from(
        root,
        std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from).as_deref(),
    )
}

/// [`target_dir`] for a given `CARGO_TARGET_DIR` value.
pub fn target_dir_from(root: &Path, env: Option<&Path>) -> PathBuf {
    env.filter(|dir| !dir.as_os_str().is_empty())
        .map_or_else(|| root.join("target"), |dir| root.join(dir))
}

pub fn build(root: &Path, flavour: Flavour) -> Result<PathBuf> {
    let identity = resolve_sign_identity(flavour)?;
    let packages = ["-q", "-p", "anclav-vmm", "-p", "anclav-cli"];
    let dir = match flavour {
        Flavour::Release => {
            // A build for people names no folder of the machine that made it.
            let status = Command::new("cargo")
                .args([&["build", "--release"][..], &packages].concat())
                .envs(crate::remap::release_vars(root, &[])?)
                .current_dir(root)
                .status()?;
            if !status.success() {
                bail!("the release build failed");
            }
            target_dir(root).join("release")
        }
        Flavour::VmTest => {
            let args = [&["build", "--profile", VM_TEST_PROFILE][..], &packages].concat();
            let vmm_hooks = ["--features", "anclav-vmm/test-hooks"];
            if !vm_test_cmd(root, &args).args(vmm_hooks).status()?.success() {
                bail!("the VM tests' build failed");
            }
            root.join(VM_TEST_TARGET).join(VM_TEST_PROFILE)
        }
    };
    let cli = dir.join("anclav");
    let vmm = dir.join("anclav-vmm");
    let entitlements = root.join("crates/vmm/hvf-entitlements.plist");
    codesign(&cli, &identity, None)?;
    codesign(&vmm, &identity, Some(&entitlements))?;
    if flavour == Flavour::Release {
        no_test_hooks(&cli, &["ANCLAV_VAULT", "ANCLAV_VMM"])?;
        no_test_hooks(&vmm, &["test-upstream-ca", "test-locate-ca"])?;
    }
    eprintln!(
        "built anclav and anclav-vmm (signed with {identity:?}) in {}",
        dir.display()
    );
    Ok(dir)
}

/// The variables only a test build honours must not even be named in a build for
/// people (a test build's binary would name them).
fn no_test_hooks(binary: &Path, hooks: &[&str]) -> Result<()> {
    let bytes = std::fs::read(binary)?;
    for hook in hooks {
        if bytes.windows(hook.len()).any(|w| w == hook.as_bytes()) {
            bail!(
                "{} names {hook}: test hooks in a build for people",
                binary.display()
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dev_and_vmtest_builds_pick_local_dev_cert_when_present_else_adhoc() {
        assert_eq!(
            resolve_identity_with(Flavour::VmTest, None, false, || true).unwrap(),
            DEV_CERT_NAME
        );
        assert_eq!(
            resolve_identity_with(Flavour::VmTest, None, false, || false).unwrap(),
            AD_HOC_SIGN
        );
        assert_eq!(
            resolve_identity_with(Flavour::Release, None, false, || true).unwrap(),
            DEV_CERT_NAME
        );
        assert_eq!(
            resolve_identity_with(Flavour::Release, None, false, || false).unwrap(),
            AD_HOC_SIGN
        );
    }

    #[test]
    fn release_signing_refuses_local_dev_cert_and_adhoc() {
        assert!(resolve_identity_with(Flavour::Release, None, true, || true).is_err());
        assert!(resolve_identity_with(Flavour::Release, Some(DEV_CERT_NAME), true, || true).is_err());
        assert!(resolve_identity_with(Flavour::Release, Some(AD_HOC_SIGN), true, || true).is_err());
        assert!(resolve_identity_with(Flavour::Release, Some(DEV_CERT_NAME), false, || true).is_err());
    }

    #[test]
    fn real_developer_id_succeeds_for_release_and_explicit_override_works_for_vmtest() {
        let dev_id = "Developer ID Application: Example Corp (TEAM123456)";
        assert_eq!(
            resolve_identity_with(Flavour::Release, Some(dev_id), true, || true).unwrap(),
            dev_id
        );
        assert_eq!(
            resolve_identity_with(Flavour::Release, Some(dev_id), false, || false).unwrap(),
            dev_id
        );
        assert_eq!(
            resolve_identity_with(Flavour::VmTest, Some(DEV_CERT_NAME), false, || false).unwrap(),
            DEV_CERT_NAME
        );
    }

    #[test]
    fn release_sign_env_is_fail_closed() {
        for off in [None, Some(""), Some("0"), Some("false"), Some(" 0 ")] {
            assert!(!parse_release_sign(off).unwrap(), "{off:?}");
        }
        for on in [Some("1"), Some("true"), Some(" 1 ")] {
            assert!(parse_release_sign(on).unwrap(), "{on:?}");
        }
        for bad in [Some("yes"), Some("TRUE"), Some("2"), Some("on")] {
            assert!(parse_release_sign(bad).is_err(), "{bad:?}");
        }
    }
}
