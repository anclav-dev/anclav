//! No path a Safe-mode build can resolve leads into the person's home (macOS
//! `sandbox-exec`): its developer tools that lie there (rustup's toolchains and
//! proxies, a tool folder of theirs) run from clones in the bridge's own folder,
//! and that folder is named by nothing stable. What the build learns goes back
//! hex-encoded, so the redactor (literal paths only) cannot hide a leak here.

#![cfg(target_os = "macos")]
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use anclav_host_build::{
    BuildOutcome, BuildRequest, BuildRunner, LocalSandboxedMac, LocalSandboxedMacConfig, evaluate_directory,
};
use tempfile::TempDir;

fn home() -> PathBuf {
    fs::canonicalize(std::env::var_os("HOME").unwrap()).unwrap()
}

fn user() -> String {
    let out = Command::new("/usr/bin/id").arg("-un").output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// The `HEX=<hex>` lines of `out`, decoded.
fn decoded(out: &BuildOutcome) -> Vec<String> {
    format!("{}\n{}", out.redacted_stdout, out.redacted_stderr)
        .lines()
        .filter_map(|l| l.split_once("HEX=").map(|(_, hex)| hex.trim()))
        .map(|hex| {
            let bytes: Vec<u8> = (0..hex.len() / 2)
                .filter_map(|i| u8::from_str_radix(hex.get(2 * i..2 * i + 2)?, 16).ok())
                .collect();
            String::from_utf8_lossy(&bytes).into_owned()
        })
        .collect()
}

/// What `seen` (paths a build resolved) gives away: none may be in the home or
/// name the user.
fn assert_neutral(seen: &[String], what: &str) {
    assert!(!seen.is_empty(), "{what}: the probe printed nothing");
    let (home, user) = (home(), user());
    for path in seen {
        assert!(!path.is_empty(), "{what}: an empty path");
        assert!(
            !Path::new(path).starts_with(&home) && (user.is_empty() || !path.contains(&user)),
            "{what}: a resolved path is in the home or names the user"
        );
    }
}

fn config(scratch: &Path) -> LocalSandboxedMacConfig {
    LocalSandboxedMacConfig::new(
        scratch.to_path_buf(),
        home(),
        "owner".into(),
        "owner-mac.local".into(),
    )
}

#[test]
fn a_tool_folder_in_the_home_runs_from_a_clone_and_the_work_folder_names_nothing_stable() {
    // Cargo's per-target temporary folder is inside the home on the test Mac.
    let under_home = TempDir::new_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let tool_bin = under_home.path().join("tool-bin");
    fs::create_dir_all(&tool_bin).unwrap();
    let probe = "#!/bin/sh\nhex() { /usr/bin/xxd -p | /usr/bin/tr -d '\\n'; echo; }\n\
                 echo \"HEX=$(cd \"$(/usr/bin/dirname \"$0\")\" && pwd -P | hex)\"\n\
                 echo \"HEX=$(pwd -P | hex)\"\n\
                 b=\"$(/usr/bin/dirname \"$0\")/back\"\n\
                 if [ -L \"$b\" ]; then echo \"HEX=$(/usr/bin/readlink \"$b\" | hex)\"; else echo BACK_GONE; fi\n";
    fs::write(tool_bin.join("probe"), probe).unwrap();
    fs::set_permissions(tool_bin.join("probe"), fs::Permissions::from_mode(0o755)).unwrap();
    // An absolute link back into the home (a `~/bin` of links to scripts): not a
    // developer-tool place, so the clone drops it.
    let script = under_home.path().join("script.sh");
    fs::write(&script, "#!/bin/sh\n").unwrap();
    std::os::unix::fs::symlink(fs::canonicalize(&script).unwrap(), tool_bin.join("back")).unwrap();
    let tmp = TempDir::new().unwrap();
    let project = tmp.path().join("app");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join("main.c"), "int main(void) { return 0; }\n").unwrap();
    let mut cfg = config(&tmp.path().join("scratch"));
    cfg.tool_dirs = vec![tool_bin];
    let (snap, _) = evaluate_directory(&project, None).unwrap();
    let mut req = BuildRequest::new("app", &project, "probe", vec![]);
    req.approved_baseline = Some(snap.into_baseline());
    req.timeout = Duration::from_secs(60);
    let outcome = LocalSandboxedMac::new(cfg.clone()).run(&req).unwrap();
    let first = decoded(&outcome);
    assert_eq!(first.len(), 2, "{} paths", first.len());
    assert!(
        outcome.redacted_stdout.contains("BACK_GONE"),
        "the link into the home is gone from the clone"
    );
    assert_neutral(&first, "a tool folder in the home");
    // The work folder: a fresh random folder per bridge, not the per-user temporary one.
    let place = |p: &str| {
        p.split('/')
            .find(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .map(str::to_owned)
    };
    let work = place(&first[1]).expect("the run works in the bridge's own folder");
    let again = decoded(&LocalSandboxedMac::new(cfg).run(&req).unwrap());
    assert_ne!(
        Some(work),
        again.get(1).and_then(|p| place(p)),
        "another bridge gets another folder"
    );
}

/// The person's cargo and rustup homes, as the bridge finds them.
fn homes() -> Option<(PathBuf, PathBuf)> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let cargo = std::env::var_os("CARGO_HOME").map_or_else(|| home.join(".cargo"), PathBuf::from);
    let rustup = std::env::var_os("RUSTUP_HOME").map_or_else(|| home.join(".rustup"), PathBuf::from);
    (cargo.join("bin/cargo").exists() && rustup.is_dir()).then_some((cargo, rustup))
}

#[test]
fn rusts_sysroot_toolchains_and_proxies_resolve_outside_the_home() {
    let Some((cargo_home, rustup_home)) = homes() else {
        eprintln!("no rustup-managed cargo on this computer, skipped");
        return;
    };
    let tmp = TempDir::new().unwrap();
    let project = tmp.path().join("probe");
    fs::create_dir_all(project.join("src")).unwrap();
    let manifest =
        "[package]\nname = \"probe\"\nversion = \"0.1.0\"\nedition = \"2021\"\nbuild = \"build.rs\"\n";
    fs::write(project.join("Cargo.toml"), manifest).unwrap();
    fs::write(project.join("src/main.rs"), "fn main() {}\n").unwrap();
    // What the build script resolves, hex-encoded so no redaction hides it.
    let build = r#"use std::{env, fs, process::Command};
fn hex(s: &str) -> String { s.bytes().map(|b| format!("{b:02x}")).collect() }
fn say(p: std::path::PathBuf) { println!("cargo:warning=HEX={}", hex(&p.display().to_string())); }
fn main() {
    let rustc = env::var("RUSTC").unwrap();
    let out = Command::new(&rustc).args(["--print", "sysroot"]).output().unwrap();
    println!("cargo:warning=HEX={}", hex(String::from_utf8_lossy(&out.stdout).trim()));
    say(fs::canonicalize(format!("{}/toolchains", env::var("RUSTUP_HOME").unwrap())).unwrap());
    for e in fs::read_dir(format!("{}/bin", env::var("CARGO_HOME").unwrap())).unwrap().flatten() {
        say(fs::canonicalize(e.path()).unwrap());
    }
    say(env::current_dir().unwrap().canonicalize().unwrap());
}
"#;
    fs::write(project.join("build.rs"), build).unwrap();
    let mut cfg = config(&tmp.path().join("scratch"));
    cfg.cargo_home_readonly = Some(cargo_home.clone());
    cfg.rustup_home_readonly = Some(rustup_home);
    cfg.tool_search_path = format!("{}:/usr/bin:/bin", cargo_home.join("bin").display());
    let (snap, _) = evaluate_directory(&project, None).unwrap();
    let mut req = BuildRequest::new("probe", &project, "cargo", vec!["build".into(), "-vv".into()]);
    req.approved_baseline = Some(snap.into_baseline());
    req.timeout = Duration::from_secs(300);
    let outcome = LocalSandboxedMac::new(cfg).run(&req).unwrap();
    assert_eq!(outcome.exit_code, 0, "stderr: {}", outcome.redacted_stderr);
    let seen = decoded(&outcome);
    assert!(
        seen.len() >= 4,
        "sysroot, toolchains, proxies and the work folder: {}",
        seen.len()
    );
    assert_neutral(&seen, "rust's paths");
}

#[test]
fn a_link_into_a_developer_tool_place_of_the_home_is_followed_and_readable() {
    // A home of its own: a tool folder whose link leads into a narrow
    // `.rustup/toolchains/<one>` and one into a private folder.
    let tmp = TempDir::new().unwrap();
    let home = fs::canonicalize(tmp.path()).unwrap().join("Users/alice");
    let tools = home.join(".tools");
    let kept = home.join(".rustup/toolchains/stage1");
    fs::create_dir_all(&tools).unwrap();
    fs::create_dir_all(&kept).unwrap();
    fs::create_dir_all(home.join(".ssh")).unwrap();
    fs::write(kept.join("marker"), "TOOLCHAIN_READ").unwrap();
    fs::write(home.join(".ssh/id"), "SECRET").unwrap();
    std::os::unix::fs::symlink(&kept, tools.join("linked")).unwrap();
    std::os::unix::fs::symlink(home.join(".ssh"), tools.join("keys")).unwrap();
    let probe = "#!/bin/sh\nd=\"$(/usr/bin/dirname \"$0\")\"\n\
                 /bin/cat \"$d/linked/marker\"; echo\n\
                 [ -e \"$d/keys\" ] && echo KEYS_REACHED\n";
    fs::write(tools.join("probe"), probe).unwrap();
    fs::set_permissions(tools.join("probe"), fs::Permissions::from_mode(0o755)).unwrap();
    let project = tmp.path().join("app");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join("main.c"), "int main(void) { return 0; }\n").unwrap();
    let mut cfg = LocalSandboxedMacConfig::new(
        tmp.path().join("scratch"),
        home,
        "alice".into(),
        "alice-mac.local".into(),
    );
    cfg.tool_dirs = vec![tools];
    let (snap, _) = evaluate_directory(&project, None).unwrap();
    let mut req = BuildRequest::new("app", &project, "probe", vec![]);
    req.approved_baseline = Some(snap.into_baseline());
    req.timeout = Duration::from_secs(60);
    let out = LocalSandboxedMac::new(cfg).run(&req).unwrap().redacted_stdout;
    assert!(out.contains("TOOLCHAIN_READ"), "{out}");
    assert!(!out.contains("KEYS_REACHED") && !out.contains("SECRET"), "{out}");
}

#[test]
fn links_to_cargo_or_library_developer_cannot_expose_credentials_or_derived_data() {
    let tmp = TempDir::new().unwrap();
    let home = fs::canonicalize(tmp.path()).unwrap().join("Users/alice");
    let tools = home.join(".tools");
    fs::create_dir_all(&tools).unwrap();
    fs::create_dir_all(home.join(".cargo/bin")).unwrap();
    fs::write(home.join(".cargo/credentials.toml"), "DUMMY_CRATES_TOKEN").unwrap();
    fs::write(home.join(".cargo/bin/helper"), "CARGO_BIN_OK").unwrap();
    fs::create_dir_all(home.join("Library/Developer/Xcode/DerivedData/Other")).unwrap();
    fs::write(
        home.join("Library/Developer/Xcode/DerivedData/Other/index"),
        "OTHER_PROJECT_INDEX",
    )
    .unwrap();
    fs::create_dir_all(home.join("Library/Developer/Xcode/UserData/Provisioning Profiles")).unwrap();
    fs::write(
        home.join("Library/Developer/Xcode/UserData/Provisioning Profiles/team.mobileprovision"),
        "TEAM_SIGNING_PROFILE",
    )
    .unwrap();
    // Whole `.cargo` and `Library/Developer` links must be dropped; a narrow
    // `.cargo/bin/<file>` link stays readable.
    std::os::unix::fs::symlink(home.join(".cargo"), tools.join("cargo_dir")).unwrap();
    std::os::unix::fs::symlink(home.join("Library/Developer"), tools.join("dev_dir")).unwrap();
    std::os::unix::fs::symlink(home.join(".cargo/bin/helper"), tools.join("helper")).unwrap();
    let probe = "#!/bin/sh\nd=\"$(/usr/bin/dirname \"$0\")\"\n\
                 /bin/cat \"$d/helper\"; echo\n\
                 /bin/cat \"$d/cargo_dir/credentials.toml\" 2>/dev/null && echo CREDS_LEAKED\n\
                 /bin/cat \"$d/dev_dir/Xcode/DerivedData/Other/index\" 2>/dev/null && echo DERIVED_LEAKED\n\
                 /bin/cat \"$d/dev_dir/Xcode/UserData/Provisioning Profiles/team.mobileprovision\" 2>/dev/null && echo PROFILE_LEAKED\n";
    fs::write(tools.join("probe"), probe).unwrap();
    fs::set_permissions(tools.join("probe"), fs::Permissions::from_mode(0o755)).unwrap();

    let project = tmp.path().join("app");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join("main.c"), "int main(void) { return 0; }\n").unwrap();
    let mut cfg = LocalSandboxedMacConfig::new(
        tmp.path().join("scratch"),
        home,
        "alice".into(),
        "alice-mac.local".into(),
    );
    cfg.tool_dirs = vec![tools];
    let (snap, _) = evaluate_directory(&project, None).unwrap();
    let mut req = BuildRequest::new("app", &project, "probe", vec![]);
    req.approved_baseline = Some(snap.into_baseline());
    req.timeout = Duration::from_secs(60);
    let out = LocalSandboxedMac::new(cfg).run(&req).unwrap().redacted_stdout;
    assert!(out.contains("CARGO_BIN_OK"), "{out}");
    for secret in [
        "DUMMY_CRATES_TOKEN",
        "OTHER_PROJECT_INDEX",
        "TEAM_SIGNING_PROFILE",
        "CREDS_LEAKED",
        "DERIVED_LEAKED",
        "PROFILE_LEAKED",
    ] {
        assert!(!out.contains(secret), "{secret} leaked: {out}");
    }
}

#[test]
fn request_program_path_and_read_roots_run_from_neutral_clones_and_reject_sensitive_roots() {
    let tmp = TempDir::new().unwrap();
    let home = fs::canonicalize(tmp.path()).unwrap().join("Users/alice");
    let sdk = home.join("sdks/my-sdk");
    fs::create_dir_all(sdk.join("bin")).unwrap();
    fs::create_dir_all(home.join(".ssh")).unwrap();
    fs::write(sdk.join("data.txt"), "SDK_DATA_OK").unwrap();
    let tool = sdk.join("bin/mytool");
    let script = "#!/bin/sh\nhex() { /usr/bin/xxd -p | /usr/bin/tr -d '\\n'; echo; }\n\
                  d=\"$(cd \"$(/usr/bin/dirname \"$0\")/..\" && pwd -P)\"\n\
                  echo \"HEX=$(printf '%s' \"$d\" | hex)\"\n\
                  /bin/cat \"$d/data.txt\"; echo\n";
    fs::write(&tool, script).unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();

    let project = tmp.path().join("app");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join("main.c"), "int main(void) { return 0; }\n").unwrap();
    let cfg = LocalSandboxedMacConfig::new(
        tmp.path().join("scratch"),
        home.clone(),
        "alice".into(),
        "alice-mac.local".into(),
    );
    let (snap, _) = evaluate_directory(&project, None).unwrap();
    let mut req = BuildRequest::new("app", &project, "mytool", vec![]);
    req.program_path = Some(tool);
    req.read_roots = vec![sdk];
    req.approved_baseline = Some(snap.into_baseline());
    req.timeout = Duration::from_secs(60);
    let out = LocalSandboxedMac::new(cfg.clone()).run(&req).unwrap();
    assert_eq!(out.exit_code, 0, "stderr: {}", out.redacted_stderr);
    assert!(
        out.redacted_stdout.contains("SDK_DATA_OK"),
        "{}",
        out.redacted_stdout
    );
    let seen = decoded(&out);
    assert_eq!(seen.len(), 1);
    assert!(
        !seen[0].contains("alice"),
        "cloned read_root must not expose username: {}",
        seen[0]
    );

    // Sensitive `read_roots` (direct or via symlink) must be rejected before running.
    for rel in [
        ".ssh",
        ".rustup",
        "Library/Developer",
        "Library/Developer/Xcode/DerivedData",
        "Library/Developer/Xcode/UserData/Provisioning Profiles",
        "Library/Developer/CoreSimulator/Devices",
    ] {
        let target = home.join(rel);
        fs::create_dir_all(&target).unwrap();
        let mut direct_req = req.clone();
        direct_req.read_roots = vec![target.clone()];
        let err = LocalSandboxedMac::new(cfg.clone()).run(&direct_req).unwrap_err();
        assert!(
            matches!(err, anclav_host_build::HostBuildError::InvalidSandboxPath { .. }),
            "expected InvalidSandboxPath for direct {rel}, got {err:?}"
        );
        let link_name = format!("sneaky-{}", rel.replace(['/', ' ', '.'], "_"));
        let sneaky = tmp.path().join(link_name);
        std::os::unix::fs::symlink(&target, &sneaky).unwrap();
        let mut link_req = req.clone();
        link_req.read_roots = vec![sneaky];
        let err = LocalSandboxedMac::new(cfg.clone()).run(&link_req).unwrap_err();
        assert!(
            matches!(err, anclav_host_build::HostBuildError::InvalidSandboxPath { .. }),
            "expected InvalidSandboxPath for symlink to {rel}, got {err:?}"
        );
    }
}
