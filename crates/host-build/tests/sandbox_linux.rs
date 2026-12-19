//! What one run of a computer's tool can reach in the Linux cage (bubblewrap):
//! no network, nothing of the person's home, nothing written outside the
//! project copy, the tool folders read-only, the output redacted, and a run
//! past its time killed whole. Skipped where bubblewrap cannot make a cage
//! (missing, or user namespaces turned off).

#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anclav_host_build::{
    BuildOutcome, BuildRequest, BuildRunner, Cage, LocalSandboxedLinux, LocalSandboxedLinuxConfig,
    detect_cage, evaluate_directory,
};
use tempfile::TempDir;

const USER: &str = "alice-secret";
const HOST: &str = "alice-laptop";
const SECRET: &str = "SECRET_IN_THE_HOME";

/// A fake home holding a secret and the project, a read-only SDK folder outside it.
struct World {
    _tmp: TempDir,
    home: PathBuf,
    project: PathBuf,
    sdk: PathBuf,
    scratch: PathBuf,
}

fn world() -> Option<World> {
    if detect_cage() != Cage::Bubblewrap {
        eprintln!("bubblewrap cannot make a cage on this computer (missing or no user namespaces), skipped");
        return None;
    }
    // Not under /tmp: a tool folder there is refused (sockets of the computer live there).
    let tmp = TempDir::new_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let home = tmp.path().join("home").join(USER);
    let project = home.join("Code/app");
    let sdk = tmp.path().join("sdk");
    fs::create_dir_all(&project).unwrap();
    fs::create_dir_all(&sdk).unwrap();
    fs::write(home.join("secret.txt"), SECRET).unwrap();
    fs::write(sdk.join("lib.txt"), "SDK_READ").unwrap();
    let home = fs::canonicalize(home).unwrap();
    Some(World {
        project: fs::canonicalize(&project).unwrap(),
        sdk: fs::canonicalize(&sdk).unwrap(),
        scratch: tmp.path().join("scratch"),
        home,
        _tmp: tmp,
    })
}

/// Runs `sh probe.sh` (the script approved) in the cage.
fn run(w: &World, script: &str, timeout: Duration) -> BuildOutcome {
    fs::write(w.project.join("probe.sh"), script).unwrap();
    let mut cfg = LocalSandboxedLinuxConfig::new(w.scratch.clone(), w.home.clone(), USER.into(), HOST.into());
    cfg.anclav_home = Some(w.home.join(".local/share/anclav-data"));
    let (snap, _) = evaluate_directory(&w.project, None).unwrap();
    let mut req = BuildRequest::new("app", &w.project, "sh", vec!["probe.sh".into()]);
    req.program_path = Some(PathBuf::from("/bin/sh"));
    req.read_roots = vec![w.sdk.clone()];
    req.approved_baseline = Some(snap.into_baseline());
    req.timeout = timeout;
    LocalSandboxedLinux::new(cfg).run(&req).unwrap()
}

fn lines(out: &BuildOutcome) -> Vec<&str> {
    out.redacted_stdout.lines().collect()
}

#[test]
fn a_run_has_no_network() {
    let Some(w) = world() else { return };
    let script = "if [ -x /usr/bin/python3 ]; then /usr/bin/python3 -c '\n\
import socket\n\
s = socket.socket()\n\
s.settimeout(3)\n\
try:\n    s.connect((\"1.1.1.1\", 80)); print(\"CONNECT_OK\")\n\
except OSError:\n    print(\"CONNECT_FAILED\")\n'; fi\n\
tail -n +3 /proc/net/dev | cut -d: -f1 | tr -d ' ' | sed 's/^/IF=/'\n";
    let out = run(&w, script, Duration::from_secs(60));
    assert_eq!(out.exit_code, 0, "{}", out.redacted_stderr);
    assert!(
        !out.redacted_stdout.contains("CONNECT_OK"),
        "{}",
        out.redacted_stdout
    );
    let ifs: Vec<_> = lines(&out).into_iter().filter(|l| l.starts_with("IF=")).collect();
    assert_eq!(ifs, ["IF=lo"], "only the loopback device exists");
    assert_eq!(
        out.landlock,
        Some(false),
        "no helper configured: bubblewrap alone"
    );
}

#[test]
fn the_person_s_home_is_not_there_and_the_run_is_a_neutral_user() {
    let Some(w) = world() else { return };
    let real_home = std::env::var("HOME").unwrap_or_default();
    let script = format!(
        "cat '{}/secret.txt' 2>/dev/null || echo NO_SECRET\n\
         ls '{real_home}' >/dev/null 2>&1 && echo REAL_HOME_SEEN || echo NO_REAL_HOME\n\
         ls /home; id -un; hostname; echo \"HOME=$HOME\"; pwd\n",
        w.home.display()
    );
    let out = run(&w, &script, Duration::from_secs(60));
    assert_eq!(out.exit_code, 0, "{}", out.redacted_stderr);
    let got = lines(&out);
    assert!(
        got.contains(&"NO_SECRET") && got.contains(&"NO_REAL_HOME"),
        "{got:?}"
    );
    assert!(!out.redacted_stdout.contains(SECRET));
    for want in ["user", "localhost", "HOME=/home/user", "/work/app"] {
        assert!(got.contains(&want), "{want} missing: {got:?}");
    }
}

#[test]
fn only_the_project_copy_home_and_tmp_are_writable_and_tools_are_read_only() {
    let Some(w) = world() else { return };
    let script = "for f in /usr/x /etc/x /x /work/x /opt/tools/0/x /opt/tools/0/lib.txt /run/x; do\n\
                    (echo x > \"$f\") 2>/dev/null && echo \"WROTE $f\"; done\n\
                  cat /opt/tools/0/lib.txt; echo\n\
                  echo ok > inside.txt && echo WROTE_PROJECT\n\
                  echo ok > \"$HOME/h\" && echo WROTE_HOME\n\
                  echo ok > /tmp/t && echo WROTE_TMP\n";
    let out = run(&w, script, Duration::from_secs(60));
    let got = lines(&out);
    assert!(got.iter().all(|l| !l.starts_with("WROTE /")), "{got:?}");
    for want in ["SDK_READ", "WROTE_PROJECT", "WROTE_HOME", "WROTE_TMP"] {
        assert!(got.contains(&want), "{want} missing: {got:?}");
    }
    assert!(
        !w.project.join("inside.txt").exists(),
        "the live project is never written"
    );
    assert_eq!(fs::read_to_string(w.sdk.join("lib.txt")).unwrap(), "SDK_READ");
}

#[test]
fn what_names_the_computer_is_redacted() {
    let Some(w) = world() else { return };
    let script = format!("echo \"{USER} on {HOST}\"; echo \"{}\" >&2\n", w.home.display());
    let out = run(&w, &script, Duration::from_secs(60));
    for text in [&out.redacted_stdout, &out.redacted_stderr] {
        assert!(!text.contains(USER) && !text.contains(HOST), "{text}");
        assert!(!text.contains(&*w.home.to_string_lossy()), "{text}");
    }
}

#[test]
fn a_run_past_its_time_is_killed_whole() {
    let Some(w) = world() else { return };
    let marker = "9876";
    let script = format!("sleep {marker} &\nsh -c 'sleep {marker}' &\nsleep {marker}\n");
    let started = Instant::now();
    let out = run(&w, &script, Duration::from_secs(2));
    assert!(out.timed_out);
    assert!(started.elapsed() < Duration::from_secs(20));
    let deadline = Instant::now() + Duration::from_secs(5);
    while sleepers(marker) > 0 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(sleepers(marker), 0, "something the run started outlived it");
}

#[test]
fn symlinks_in_home_tool_dirs_never_expose_home_or_username() {
    use std::os::unix::fs::symlink;

    let Some(w) = world() else { return };
    let home_sdk = w.home.join("my-sdk");
    fs::create_dir_all(home_sdk.join("bin")).unwrap();
    fs::create_dir_all(home_sdk.join("lib")).unwrap();
    fs::write(home_sdk.join("lib/data.txt"), "INTERNAL_OK").unwrap();
    symlink(w.home.join("secret.txt"), home_sdk.join("bin/leak")).unwrap();
    symlink(home_sdk.join("lib/data.txt"), home_sdk.join("bin/internal")).unwrap();

    fs::write(
        w.project.join("probe.sh"),
        "if [ -L /opt/tools/0/bin/leak ]; then echo \"LEAK=$(readlink /opt/tools/0/bin/leak)\"; else echo LEAK_GONE; fi\n\
         echo \"INTERNAL=$(readlink /opt/tools/0/bin/internal)\"\n\
         cat /opt/tools/0/bin/internal; echo\n",
    )
    .unwrap();
    let mut cfg = LocalSandboxedLinuxConfig::new(w.scratch.clone(), w.home.clone(), USER.into(), HOST.into());
    cfg.anclav_home = Some(w.home.join(".local/share/anclav-data"));
    let (snap, _) = evaluate_directory(&w.project, None).unwrap();
    let mut req = BuildRequest::new("app", &w.project, "sh", vec!["probe.sh".into()]);
    req.program_path = Some(PathBuf::from("/bin/sh"));
    req.read_roots = vec![home_sdk];
    req.approved_baseline = Some(snap.into_baseline());
    req.timeout = Duration::from_secs(60);
    let out = LocalSandboxedLinux::new(cfg).run(&req).unwrap();
    assert_eq!(out.exit_code, 0, "{}", out.redacted_stderr);
    let got = lines(&out);
    assert!(got.contains(&"LEAK_GONE"), "{got:?}");
    assert!(got.contains(&"INTERNAL=../lib/data.txt"), "{got:?}");
    assert!(got.contains(&"INTERNAL_OK"), "{got:?}");
    assert!(!out.redacted_stdout.contains(USER), "{}", out.redacted_stdout);
}

/// Processes whose command line is `sleep <marker>`.
fn sleepers(marker: &str) -> usize {
    let want = format!("sleep\0{marker}\0");
    fs::read_dir("/proc")
        .unwrap()
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .bytes()
                .all(|b| b.is_ascii_digit())
        })
        .filter_map(|e| fs::read(Path::new("/proc").join(e.file_name()).join("cmdline")).ok())
        .filter(|cmd| cmd.ends_with(want.as_bytes()) || cmd == want.as_bytes())
        .count()
}
