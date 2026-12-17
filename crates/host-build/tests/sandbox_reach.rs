//! What one run of a developer tool can reach on the Mac (macOS `sandbox-exec`):
//! `xcrun` starts any program on its `PATH`, so a shell through it is the widest
//! a run gets. It still lists nothing the person installed and reads nothing that
//! names the system build or the Mac itself, while the tools build as before. The
//! paths are in a script file of the project, as the argument rules refuse them as
//! arguments.

#![cfg(target_os = "macos")]
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use anclav_host_build::{
    BuildOutcome, BuildRequest, BuildRunner, LocalSandboxedMac, LocalSandboxedMacConfig, evaluate_directory,
};
use tempfile::TempDir;

/// The selected developer directory, when this Mac has one.
fn developer_dir() -> Option<PathBuf> {
    let out = Command::new("/usr/bin/xcode-select").arg("-p").output().ok()?;
    let dir = PathBuf::from(String::from_utf8(out.stdout).ok()?.trim());
    (out.status.success() && dir.is_dir()).then_some(dir)
}

/// Runs `xcrun args` in a project holding `files`, its build scripts approved.
fn xcrun(files: &[(&str, &str)], args: &[&str]) -> Option<BuildOutcome> {
    let Some(dev) = developer_dir() else {
        eprintln!("no developer directory on this computer, skipped");
        return None;
    };
    let tmp = TempDir::new().unwrap();
    let home = fs::canonicalize(std::env::var_os("HOME").unwrap()).unwrap();
    let project = tmp.path().join("app");
    fs::create_dir_all(&project).unwrap();
    for (name, text) in files {
        fs::write(project.join(name), text).unwrap();
    }
    let mut cfg = LocalSandboxedMacConfig::new(
        tmp.path().join("scratch"),
        home,
        "owner".into(),
        "owner-mac.local".into(),
    );
    cfg.developer_dir = Some(dev);
    let (snap, _) = evaluate_directory(&project, None).unwrap();
    let mut req = BuildRequest::new(
        "app",
        &project,
        "xcrun",
        args.iter().map(|a| (*a).to_owned()).collect(),
    );
    req.approved_baseline = Some(snap.into_baseline());
    req.timeout = Duration::from_secs(120);
    Some(LocalSandboxedMac::new(cfg).run(&req).unwrap())
}

#[test]
fn a_shell_through_xcrun_lists_nothing_the_person_installed_nor_the_system_build() {
    let script = "for d in /opt /opt/homebrew /opt/homebrew/bin /usr/local /usr/local/bin \
                  /Library/Frameworks /Applications; do ls \"$d\"; echo \"$d\"/*; done; \
                  cat /System/Library/CoreServices/SystemVersion.plist; \
                  cat /System/Library/CoreServices/.SystemVersionPlatform.plist; \
                  ls /opt/homebrew/bin/* >/dev/null 2>&1 && echo RAN_HOMEBREW; exit 0";
    // A script file: the argument rules would refuse the paths as arguments.
    let Some(out) = xcrun(&[("probe.sh", script)], &["sh", "probe.sh"]) else {
        return;
    };
    assert_eq!(out.exit_code, 0, "stderr: {}", out.redacted_stderr);
    for dir in [
        "/opt/homebrew/bin",
        "/usr/local/bin",
        "/Library/Frameworks",
        "/Applications",
    ] {
        let Ok(entries) = fs::read_dir(dir) else { continue };
        for entry in entries.flatten().take(50) {
            let name = entry.file_name().to_string_lossy().into_owned();
            assert!(
                !out.redacted_stdout.contains(&format!("{dir}/{name}"))
                    && !out.redacted_stdout.lines().any(|l| l == name),
                "{dir}/{name} reached the build: {}",
                out.redacted_stdout
            );
        }
    }
    assert!(
        !out.redacted_stdout.contains("ProductBuildVersion"),
        "{}",
        out.redacted_stdout
    );
    assert!(!out.redacted_stdout.contains("RAN_HOMEBREW"));
}

#[test]
fn xcrun_cc_and_make_still_build_and_run_with_the_system_build_unreadable() {
    let files = [
        (
            "x.c",
            "#include <stdio.h>\nint main(void) { puts(\"c ok\"); return 0; }\n",
        ),
        ("Makefile", "all:\n\tcc x.c -o made\n\t./made\n"),
    ];
    let Some(out) = xcrun(&files, &["sh", "-c", "clang x.c -o direct && ./direct && make"]) else {
        return;
    };
    assert_eq!(
        out.exit_code, 0,
        "stdout: {}\nstderr: {}",
        out.redacted_stdout, out.redacted_stderr
    );
    assert_eq!(
        out.redacted_stdout.matches("c ok").count(),
        2,
        "{}",
        out.redacted_stdout
    );
    assert!(
        !out.redacted_stderr.contains("unable to read SDK settings"),
        "the SDK is named: {}",
        out.redacted_stderr
    );
}

/// Reads the I/O Registry's platform entry and the host UUID the way any program can.
const IOKIT_PY: &str = r"import ctypes
iokit = ctypes.cdll.LoadLibrary('/System/Library/Frameworks/IOKit.framework/IOKit')
cf = ctypes.cdll.LoadLibrary('/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation')
iokit.IOServiceMatching.restype = ctypes.c_void_p
iokit.IOServiceGetMatchingService.restype = ctypes.c_uint
iokit.IOServiceGetMatchingService.argtypes = [ctypes.c_uint, ctypes.c_void_p]
cf.CFStringCreateWithCString.restype = ctypes.c_void_p
cf.CFStringCreateWithCString.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_uint]
iokit.IORegistryEntryCreateCFProperty.restype = ctypes.c_void_p
iokit.IORegistryEntryCreateCFProperty.argtypes = [ctypes.c_uint, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_uint]
cf.CFStringGetCString.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_long, ctypes.c_uint]
svc = iokit.IOServiceGetMatchingService(0, iokit.IOServiceMatching(b'IOPlatformExpertDevice'))
for name in (b'IOPlatformUUID', b'IOPlatformSerialNumber'):
    key = cf.CFStringCreateWithCString(None, name, 0x08000100)
    value = iokit.IORegistryEntryCreateCFProperty(svc, key, None, 0)
    buf = ctypes.create_string_buffer(256)
    if value and cf.CFStringGetCString(value, buf, 256, 0x08000100):
        print(name.decode(), buf.value.decode())
libc = ctypes.CDLL(None)
uuid = ctypes.create_string_buffer(16)
wait = (ctypes.c_long * 2)(0, 0)
if libc.gethostuuid(uuid, wait) == 0:
    print('gethostuuid', uuid.raw.hex())
print('PROBED')
";

/// Every way to the Mac's identity a build has: the I/O Registry (`ioreg`,
/// `system_profiler`, `IOKit` from python), NVRAM, `gethostuuid`, the host port
/// (`hostinfo`), the volumes under `/System/Volumes`, the other processes (`lsof`,
/// `proc_pidpath`), the login name, the data-volume folders firmlinked into
/// `/System/Library`, the kernels, the mount table and Apple's install receipts.
const IDENTITY_PROBE: &str = "#!/bin/sh\n\
    /usr/sbin/ioreg -l -w0 2>&1 | /usr/bin/grep -E 'IOPlatform|model|IOKitBuildVersion|board-id|serial'\n\
    /usr/sbin/ioreg -rd1 -c IOPlatformExpertDevice 2>&1\n\
    /usr/sbin/ioreg -w0 -d3 2>&1\n\
    echo \"NVRAM_LINES=$(/usr/sbin/nvram -p 2>/dev/null | /usr/bin/wc -l | /usr/bin/tr -d ' ')\"\n\
    /usr/sbin/system_profiler SPHardwareDataType SPSoftwareDataType 2>&1\n\
    /usr/bin/python3 iokit.py 2>&1\n\
    /usr/bin/hostinfo 2>&1\n\
    for d in /System/Volumes /System/Volumes/Preboot /System/Volumes/xarts /System/Volumes/Hardware; do\n\
      /bin/ls \"$d\" 2>/dev/null && echo \"LEAK_listed_$d\"\n\
    done\n\
    echo \"LSOF_PIDS=$(/usr/sbin/lsof -n -P 2>/dev/null | /usr/bin/awk 'NR>1{print $2}' | /usr/bin/sort -u | /usr/bin/wc -l | /usr/bin/tr -d ' ')\"\n\
    /usr/bin/python3 -c 'import ctypes; b = ctypes.create_string_buffer(4096); \
    print(\"PID1_PATH=%d\" % ctypes.CDLL(None).proc_pidpath(1, b, 4096))' 2>&1\n\
    echo \"LOGNAME=$(/usr/bin/logname 2>/dev/null)\"\n\
    /usr/bin/perl -e 'print \"GETLOGIN=\", (getlogin() // \"\"), \"\\n\"' 2>&1\n\
    echo \"CACHES=$(/bin/ls /System/Library/Caches 2>/dev/null | /usr/bin/wc -l | /usr/bin/tr -d ' ')\"\n\
    /bin/cat /System/Library/Caches/*.plist 2>/dev/null\n\
    /usr/bin/grep -a -o -m1 'Darwin Kernel Version[^/]*' /System/Library/Kernels/kernel* 2>/dev/null\n\
    echo \"DF_LINES=$(/bin/df 2>/dev/null | /usr/bin/wc -l | /usr/bin/tr -d ' ')\"\n\
    echo \"RECEIPTS=$(/bin/ls /Library/Apple/System/Library/Receipts 2>/dev/null | /usr/bin/wc -l | /usr/bin/tr -d ' ')\"\n\
    exit 0\n";

/// `program args` outside any sandbox, its output as text.
fn outside(program: &str, args: &[&str]) -> String {
    Command::new(program)
        .args(args)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

/// What names this Mac, by label (the values are never printed).
fn identity() -> Vec<(&'static str, String)> {
    let platform = outside("/usr/sbin/ioreg", &["-rd1", "-c", "IOPlatformExpertDevice"]);
    let quoted = |key: &str| {
        platform
            .lines()
            .find(|l| l.contains(&format!("\"{key}\" = \"")))
            .and_then(|l| l.rsplit('"').nth(1))
            .map(str::to_owned)
    };
    let mut out = Vec::new();
    if let Some(uuid) = quoted("IOPlatformUUID") {
        out.push(("hardware UUID (hex)", uuid.replace('-', "").to_lowercase()));
        out.push(("hardware UUID", uuid));
    }
    out.extend(quoted("IOPlatformSerialNumber").map(|s| ("serial number", s)));
    // The platform entry's name, the board ID: `+-o <name>  <class IOPlatformExpertDevice …`.
    out.extend(
        platform
            .lines()
            .find_map(|l| l.trim_start().strip_prefix("+-o "))
            .and_then(|l| l.split_whitespace().next())
            .map(|board| ("board ID", board.to_owned())),
    );
    let sysctl = |name: &str| outside("/usr/sbin/sysctl", &["-n", name]).trim().to_owned();
    out.push(("model", sysctl("hw.model")));
    out.push(("system build", sysctl("kern.osversion")));
    let kernel = sysctl("kern.version");
    out.extend(
        kernel
            .split("root:")
            .nth(1)
            .and_then(|k| k.split('/').next())
            .map(|k| ("kernel build", k.to_owned())),
    );
    let user = outside("/usr/bin/id", &["-un"]).trim().to_owned();
    out.push(("user name", user));
    // `/System/Library/Caches/<data volume UUID>.plist`.
    if let Ok(entries) = fs::read_dir("/System/Library/Caches") {
        out.extend(entries.flatten().filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let stem = name.strip_suffix(".plist")?.to_owned();
            (stem.len() == 36 && stem.matches('-').count() == 4).then_some(("data volume UUID", stem))
        }));
    }
    if let Ok(entries) = fs::read_dir("/System/Volumes/Preboot") {
        out.extend(entries.flatten().filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            (name.len() == 36 && name.matches('-').count() == 4).then_some(("volume group UUID", name))
        }));
    }
    out.retain(|(_, v)| v.len() >= 4);
    out
}

#[test]
fn a_build_reads_no_serial_number_hardware_uuid_model_kernel_build_nor_nvram() {
    let secrets = identity();
    assert!(
        secrets.iter().any(|(label, _)| *label == "hardware UUID"),
        "the test reads the hardware UUID outside"
    );
    let tmp = TempDir::new().unwrap();
    let project = tmp.path().join("app");
    let tool_bin = tmp.path().join("tool-bin");
    fs::create_dir_all(&project).unwrap();
    fs::create_dir_all(&tool_bin).unwrap();
    fs::write(project.join("iokit.py"), IOKIT_PY).unwrap();
    let cargo = tool_bin.join("cargo");
    fs::write(&cargo, IDENTITY_PROBE).unwrap();
    fs::set_permissions(&cargo, fs::Permissions::from_mode(0o755)).unwrap();
    let mut cfg = LocalSandboxedMacConfig::new(
        tmp.path().join("scratch"),
        fs::canonicalize(std::env::var_os("HOME").unwrap()).unwrap(),
        "owner".into(),
        "owner-mac.local".into(),
    );
    cfg.tool_dirs = vec![fs::canonicalize(&tool_bin).unwrap()];
    cfg.developer_dir = developer_dir();
    let (snap, _) = evaluate_directory(&project, None).unwrap();
    let mut req = BuildRequest::new("app", &project, "cargo", vec!["probe".into()]);
    req.approved_baseline = Some(snap.into_baseline());
    req.timeout = Duration::from_secs(120);
    let outcome = LocalSandboxedMac::new(cfg).run(&req).unwrap();
    let out = format!("{}\n{}", outcome.redacted_stdout, outcome.redacted_stderr);
    assert!(out.contains("PROBED"), "the probes ran: {out}");
    let mut leaks = Vec::new();
    for (expected, what) in [
        ("NVRAM_LINES=0", "NVRAM"),
        ("PID1_PATH=0", "other processes (proc_pidpath)"),
        ("CACHES=0", "the firmlinked /System/Library/Caches"),
        ("DF_LINES=0", "the mount table"),
        ("RECEIPTS=0", "Apple's install receipts"),
    ] {
        if !out.lines().any(|l| l == expected) {
            leaks.push(what.to_owned());
        }
    }
    // Outside, lsof lists hundreds of processes; inside, at most the run's own.
    let lsof = out.lines().find_map(|l| l.strip_prefix("LSOF_PIDS="));
    if lsof.and_then(|n| n.parse::<u32>().ok()).is_none_or(|n| n > 10) {
        leaks.push(format!("other processes (lsof: {lsof:?})"));
    }
    if out.contains("LEAK") {
        leaks.push("the volumes under /System/Volumes".to_owned());
    }
    let user = secrets
        .iter()
        .find(|(l, _)| *l == "user name")
        .map(|(_, v)| v.clone());
    for line in ["LOGNAME=", "GETLOGIN="] {
        let said = out.lines().find_map(|l| l.strip_prefix(line)).unwrap_or_default();
        if user.as_deref().is_some_and(|u| !u.is_empty() && said == u) {
            leaks.push(format!("the user name ({line})"));
        }
    }
    for (label, value) in secrets.iter().filter(|(l, v)| *l != "user name" && !v.is_empty()) {
        let value = value.to_lowercase();
        // The line it came in, the value itself left out.
        if let Some(line) = out.lines().find(|l| l.to_lowercase().contains(&value)) {
            leaks.push(format!(
                "the {label}: {}",
                line.to_lowercase().replace(&value, "<value>")
            ));
        }
    }
    assert!(leaks.is_empty(), "reached the build: {leaks:#?}");
}
