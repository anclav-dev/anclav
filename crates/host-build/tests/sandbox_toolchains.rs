//! What a sandboxed build can learn about the Mac (its identity, its processes),
//! and that real toolchains still work with what it may read (macOS
//! `sandbox-exec`). Swift is refused in Restricted mode before anything runs
//! (`tests/runner_hardening.rs`).

#![cfg(target_os = "macos")]
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

use std::fmt::Write as _;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Duration;

use anclav_host_build::{
    BuildRequest, BuildRunner, LocalSandboxedMac, LocalSandboxedMacConfig, SeatbeltConfig,
    evaluate_directory, generate_profile,
};
use sha2::Digest as _;
use tempfile::TempDir;

/// Sysctls that name the Mac: a build reads none of them.
const IDENTIFYING: [&str; 13] = [
    "hw.model",
    "machdep.cpu.brand_string",
    "hw.memsize",
    "kern.boottime",
    "kern.uuid",
    "kern.osversion",
    "kern.monotoniclock_offset_usecs",
    "kern.monotonicclock_usecs",
    "security.mac.sandbox.sentinel",
    "kern.maxvnodes",
    "kern.maxproc",
    "kern.maxfilesperproc",
    "hw.perflevel0.physicalcpu",
];

#[test]
fn a_build_sees_utc_and_none_of_the_macs_identity() {
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().join("home");
    let project = home.join("Code/demo");
    let tool_bin = tmp.path().join("tool-bin");
    fs::create_dir_all(project.join("src")).unwrap();
    fs::create_dir_all(&tool_bin).unwrap();
    fs::write(project.join("Cargo.toml"), "[package]\nname = \"demo\"\n").unwrap();
    fs::write(project.join("src/main.rs"), "fn main() {}\n").unwrap();
    // `sysctl` prints nothing for a value it may not read, with or without an error.
    let mut script = String::from(
        "#!/bin/sh\n\
         echo \"ZONE=$(/bin/date +%Z)\"\n\
         [ -n \"$(/usr/sbin/sysctl -n hw.ncpu)\" ] && echo NCPU_READABLE\n\
         /bin/cat /etc/localtime >/dev/null 2>&1 && echo LEAK_localtime\n\
         /usr/bin/readlink /etc/localtime && echo LEAK_localtime_link\n\
         /bin/ls /etc/ssh >/dev/null 2>&1 && echo LEAK_ssh_host_keys\n\
         /bin/cat /etc/hosts >/dev/null 2>&1 && echo LEAK_hosts\n\
         /bin/ls /etc >/dev/null 2>&1 && echo LEAK_etc_listing\n\
         /bin/cat /System/Library/CoreServices/SystemVersion.plist >/dev/null 2>&1 && echo LEAK_system_build\n\
         for d in /opt /opt/homebrew /usr/local /Library/Frameworks /Applications; do\n\
           [ -e \"$d\" ] && /bin/ls \"$d\" >/dev/null 2>&1 && echo \"LEAK_listed_$d\"\n\
         done\n",
    );
    for name in IDENTIFYING {
        writeln!(
            script,
            "[ -n \"$(/usr/sbin/sysctl -n {name} 2>/dev/null)\" ] && echo LEAK_{name}"
        )
        .unwrap();
    }
    script.push_str("exit 0\n");
    let cargo = tool_bin.join("cargo");
    fs::write(&cargo, script).unwrap();
    fs::set_permissions(&cargo, fs::Permissions::from_mode(0o755)).unwrap();
    let tool_bin = fs::canonicalize(&tool_bin).unwrap();
    let mut cfg = LocalSandboxedMacConfig::new(
        tmp.path().join("scratch"),
        fs::canonicalize(&home).unwrap(),
        "owner".into(),
        "owner-mac.local".into(),
    );
    cfg.tool_dirs = vec![tool_bin.clone()];
    let runner = LocalSandboxedMac::new(cfg);
    let (snap, _) = evaluate_directory(&project, None).unwrap();
    let mut req = BuildRequest::new("demo", &project, "cargo", vec!["check".into()]);
    req.approved_baseline = Some(snap.into_baseline());
    req.timeout = Duration::from_secs(15);
    let outcome = runner.run(&req).unwrap();
    let out = &outcome.redacted_stdout;
    assert_eq!(outcome.exit_code, 0, "stderr: {}", outcome.redacted_stderr);
    assert!(out.contains("ZONE=UTC"), "{out}");
    assert!(out.contains("NCPU_READABLE"), "what toolchains need stays: {out}");
    assert!(!out.contains("LEAK"), "{out}");
}

/// A Seatbelt profile like a build's, with `extra` readable; its scratch folders.
fn profile(work: &Path, extra: Vec<PathBuf>) -> (PathBuf, PathBuf, PathBuf) {
    let [snap, home, tmp] = ["snap", "home", "tmp"].map(|d| {
        fs::create_dir_all(work.join(d)).unwrap();
        fs::canonicalize(work.join(d)).unwrap()
    });
    let real_home = fs::canonicalize(std::env::var_os("HOME").unwrap()).unwrap();
    let sb = generate_profile(&SeatbeltConfig {
        snapshot_dir: snap.clone(),
        scratch_home: home.clone(),
        scratch_tmp: tmp.clone(),
        real_home,
        anclav_home: None,
        extra_readonly_roots: extra,
    })
    .unwrap();
    let path = work.join("build.sb");
    fs::write(&path, sb).unwrap();
    (path, snap, tmp)
}

/// The SDK the runner names to the tools (its version files are unreadable in a build).
fn sdk() -> Option<String> {
    let out = Command::new("/usr/bin/xcrun")
        .arg("--show-sdk-path")
        .output()
        .ok()?;
    let path = String::from_utf8(out.stdout).ok()?.trim().to_owned();
    (out.status.success() && !path.is_empty()).then_some(path)
}

/// `program args` in `dir`, sandboxed by `sb` when given, with a build's environment.
fn run(sb: Option<&Path>, dir: &Path, tmp: &Path, program: &Path, args: &[&str]) -> Output {
    let mut cmd = match sb {
        Some(sb) => {
            let mut c = Command::new("/usr/bin/sandbox-exec");
            c.arg("-f").arg(sb).arg(program);
            c
        }
        None => Command::new(program),
    };
    cmd.args(args)
        .current_dir(dir)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", tmp)
        .env("TMPDIR", tmp)
        .env("TZ", "UTC")
        .envs(sdk().map(|sdk| ("SDKROOT", sdk)))
        .output()
        .unwrap()
}

#[test]
fn rustc_and_clang_still_build_under_the_profile() {
    let rustc = PathBuf::from(std::env::var_os("CARGO").unwrap()).with_file_name("rustc");
    let toolchain = fs::canonicalize(rustc.parent().unwrap().parent().unwrap()).unwrap();
    let tmp = TempDir::new().unwrap();
    let (sb, snap, scratch) = profile(tmp.path(), vec![toolchain]);
    fs::write(snap.join("main.rs"), "fn main() { println!(\"rust ok\"); }\n").unwrap();
    fs::write(snap.join("x.c"), "int main(void) { return 0; }\n").unwrap();
    let clang = PathBuf::from("/usr/bin/clang");
    for (name, program, args) in [
        ("rustc", &rustc, ["main.rs", "-o", "main-rs"]),
        ("clang", &clang, ["x.c", "-o", "main-c"]),
    ] {
        let inside = run(Some(&sb), &snap, &scratch, program, &args);
        assert!(
            inside.status.success(),
            "{name} under the profile: {}",
            String::from_utf8_lossy(&inside.stderr)
        );
    }
    let ran = run(Some(&sb), &snap, &scratch, &snap.join("main-rs"), &[]);
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "rust ok\n");
}

#[test]
fn python_perl_git_and_xcrun_still_run_under_the_profile() {
    let tmp = TempDir::new().unwrap();
    let (sb, snap, scratch) = profile(tmp.path(), vec![]);
    let git = "git init -q && echo x > f && git add f && \
               git -c user.name=a -c user.email=a@b commit -qm x && echo GIT_OK";
    for (name, program, args, said) in [
        (
            "python3",
            "/usr/bin/python3",
            vec!["-c", "import ssl, json, ctypes, hashlib; print('PY_OK')"],
            "PY_OK",
        ),
        (
            "perl",
            "/usr/bin/perl",
            vec!["-MPOSIX", "-MFile::Temp", "-e", "print qq(PERL_OK\\n)"],
            "PERL_OK",
        ),
        ("git", "/bin/sh", vec!["-c", git], "GIT_OK"),
        ("xcrun", "/usr/bin/xcrun", vec!["--find", "clang"], "clang"),
    ] {
        let ran = run(Some(&sb), &snap, &scratch, Path::new(program), &args);
        assert!(
            String::from_utf8_lossy(&ran.stdout).contains(said),
            "{name} under the profile: {}",
            String::from_utf8_lossy(&ran.stderr)
        );
    }
}

#[test]
fn a_build_cannot_list_the_macs_processes_or_their_command_lines() {
    let tmp = TempDir::new().unwrap();
    let (sb, snap, scratch) = profile(tmp.path(), vec![]);
    let ps = Path::new("/bin/ps");
    let args = ["-axww", "-o", "pid=,args="];
    // Outside, the same listing names the Mac's own processes.
    let outside = String::from_utf8_lossy(&run(None, &snap, &scratch, ps, &args).stdout).into_owned();
    assert!(outside.contains("launchd"), "{outside}");
    let inside = run(Some(&sb), &snap, &scratch, ps, &args);
    let listed = String::from_utf8_lossy(&inside.stdout);
    let me = std::process::id().to_string();
    assert!(!listed.contains("launchd"), "{listed}");
    assert!(
        !listed
            .lines()
            .any(|l| l.split_whitespace().next() == Some(me.as_str())),
        "the test process itself stays unseen: {listed}"
    );
}

/// The person's cargo and rustup homes, as the bridge finds them.
fn homes() -> Option<(PathBuf, PathBuf)> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let cargo = std::env::var_os("CARGO_HOME").map_or_else(|| home.join(".cargo"), PathBuf::from);
    let rustup = std::env::var_os("RUSTUP_HOME").map_or_else(|| home.join(".rustup"), PathBuf::from);
    (cargo.join("bin/cargo").exists() && rustup.is_dir()).then_some((cargo, rustup))
}

/// A cached `cfg-if` (no dependencies of its own): its version and `.crate`.
fn cached_cfg_if(cargo: &Path) -> Option<(String, PathBuf)> {
    let cache = fs::read_dir(cargo.join("registry/cache")).ok()?;
    cache.flatten().find_map(|dir| {
        fs::read_dir(dir.path()).ok()?.flatten().find_map(|f| {
            let name = f.file_name().into_string().ok()?;
            let version = name.strip_prefix("cfg-if-")?.strip_suffix(".crate")?.to_owned();
            Some((version, f.path()))
        })
    })
}

#[test]
fn a_real_cargo_build_gets_its_locked_crates_and_none_of_the_persons_cargo_home() {
    let Some((cargo_home, rustup_home)) = homes() else {
        eprintln!("no rustup-managed cargo on this computer, skipped");
        return;
    };
    let Some((version, crate_file)) = cached_cfg_if(&cargo_home) else {
        eprintln!("no cached cfg-if crate, skipped");
        return;
    };
    let mut checksum = String::new();
    for b in sha2::Sha256::digest(fs::read(&crate_file).unwrap()) {
        write!(checksum, "{b:02x}").unwrap();
    }
    let tmp = TempDir::new().unwrap();
    let project = tmp.path().join("app");
    fs::create_dir_all(project.join("src")).unwrap();
    let manifest = format!(
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
         [dependencies]\ncfg-if = \"={version}\"\n"
    );
    fs::write(project.join("Cargo.toml"), manifest).unwrap();
    let lock = format!(
        "version = 4\n\n[[package]]\nname = \"app\"\nversion = \"0.1.0\"\ndependencies = [\n \"cfg-if\",\n]\n\n\
         [[package]]\nname = \"cfg-if\"\nversion = \"{version}\"\n\
         source = \"registry+https://github.com/rust-lang/crates.io-index\"\nchecksum = \"{checksum}\"\n"
    );
    fs::write(project.join("Cargo.lock"), lock).unwrap();
    // Built with the locked crate; its test fails if it can list the person's
    // registry or git checkouts.
    let source = format!(
        "cfg_if::cfg_if! {{ if #[cfg(unix)] {{ fn main() {{}} }} else {{ fn main() {{}} }} }}\n\
         #[test]\nfn the_persons_cargo_home_is_unreadable() {{\n\
         for d in [\"{0}/registry\", \"{0}/git\"] {{ assert!(std::fs::read_dir(d).is_err(), \"{{d}}\"); }}\n}}\n",
        fs::canonicalize(&cargo_home).unwrap().display()
    );
    fs::write(project.join("src/main.rs"), source).unwrap();
    let mut cfg = LocalSandboxedMacConfig::new(
        tmp.path().join("scratch"),
        fs::canonicalize(std::env::var_os("HOME").unwrap()).unwrap(),
        "owner".into(),
        "owner-mac.local".into(),
    );
    cfg.cargo_home_readonly = Some(cargo_home.clone());
    cfg.rustup_home_readonly = Some(rustup_home);
    cfg.tool_search_path = format!("{}:/usr/bin:/bin", cargo_home.join("bin").display());
    let (snap, _) = evaluate_directory(&project, None).unwrap();
    let mut req = BuildRequest::new("app", &project, "cargo", vec!["test".into(), "--offline".into()]);
    req.approved_baseline = Some(snap.into_baseline());
    req.timeout = Duration::from_secs(300);
    let outcome = LocalSandboxedMac::new(cfg).run(&req).unwrap();
    assert_eq!(
        outcome.exit_code, 0,
        "stdout: {}\nstderr: {}",
        outcome.redacted_stdout, outcome.redacted_stderr
    );
    assert!(
        outcome.redacted_stdout.contains("1 passed"),
        "{}",
        outcome.redacted_stdout
    );
}

#[test]
fn a_crate_without_dependencies_builds_without_a_lock() {
    let Some((cargo_home, rustup_home)) = homes() else {
        eprintln!("no rustup-managed cargo on this computer, skipped");
        return;
    };
    let tmp = TempDir::new().unwrap();
    // `cargo new`: a manifest, no lock, nothing to resolve or fetch.
    let project = tmp.path().join("fresh");
    fs::create_dir_all(project.join("src")).unwrap();
    let manifest = "[package]\nname = \"fresh\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\n";
    fs::write(project.join("Cargo.toml"), manifest).unwrap();
    fs::write(project.join("src/main.rs"), "fn main() {}\n").unwrap();
    let mut cfg = LocalSandboxedMacConfig::new(
        tmp.path().join("scratch"),
        fs::canonicalize(std::env::var_os("HOME").unwrap()).unwrap(),
        "owner".into(),
        "owner-mac.local".into(),
    );
    cfg.cargo_home_readonly = Some(cargo_home.clone());
    cfg.rustup_home_readonly = Some(rustup_home);
    cfg.tool_search_path = format!("{}:/usr/bin:/bin", cargo_home.join("bin").display());
    let (snap, _) = evaluate_directory(&project, None).unwrap();
    let mut req = BuildRequest::new("fresh", &project, "cargo", vec!["build".into()]);
    req.approved_baseline = Some(snap.into_baseline());
    req.timeout = Duration::from_secs(300);
    let outcome = LocalSandboxedMac::new(cfg).run(&req).unwrap();
    assert_eq!(
        outcome.exit_code, 0,
        "stdout: {}\nstderr: {}",
        outcome.redacted_stdout, outcome.redacted_stderr
    );
}
