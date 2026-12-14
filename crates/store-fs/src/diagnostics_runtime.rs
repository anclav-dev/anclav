//! Hypervisor, macOS entitlement, and `libkrun` runtime discovery checks.

use std::path::{Path, PathBuf};
#[cfg(target_os = "macos")]
use std::process::{Command, Stdio};
#[cfg(target_os = "macos")]
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
use super::host;
use super::redact::sanitize;
use super::{CheckStatus, DoctorCheck};

#[cfg(target_os = "macos")]
const HYPERVISOR_ENTITLEMENT: &str = "com.apple.security.hypervisor";
/// Maximum time allowed for `codesign` or `otool` inspection before killing.
#[cfg(target_os = "macos")]
const INSPECT_CMD_TIMEOUT: Duration = Duration::from_secs(3);
#[cfg(target_os = "macos")]
const INSPECT_POLL: Duration = Duration::from_millis(20);

fn mk(
    id: &'static str,
    label: &'static str,
    status: CheckStatus,
    summary: String,
    detail: Option<String>,
) -> DoctorCheck {
    DoctorCheck {
        id,
        label,
        status,
        summary,
        detail,
    }
}

pub(super) fn check_hypervisor(vmm_path: &Path) -> DoctorCheck {
    const ID: &str = "hypervisor";
    const LABEL: &str = "Hypervisor & permissions";
    if !vmm_path.is_file() {
        return mk(
            ID,
            LABEL,
            CheckStatus::Fail,
            format!(
                "anclav-vmm not found at {}",
                sanitize(&vmm_path.display().to_string())
            ),
            None,
        );
    }
    #[cfg(target_os = "macos")]
    {
        if host::run_stdout("sysctl", &["-n", "kern.hv_support"]).is_some_and(|s| s.trim() != "1") {
            return mk(
                ID,
                LABEL,
                CheckStatus::Fail,
                "Hypervisor.framework is not supported on this computer (kern.hv_support=0)".into(),
                None,
            );
        }
        match has_hypervisor_entitlement(vmm_path) {
            Ok(true) => mk(
                ID,
                LABEL,
                CheckStatus::Ok,
                "anclav-vmm present with com.apple.security.hypervisor entitlement".into(),
                None,
            ),
            Ok(false) => mk(
                ID,
                LABEL,
                CheckStatus::Fail,
                "anclav-vmm is missing the com.apple.security.hypervisor entitlement".into(),
                Some(sanitize(&vmm_path.display().to_string())),
            ),
            Err(err) => mk(
                ID,
                LABEL,
                CheckStatus::Warn,
                format!("could not inspect codesign entitlements: {}", sanitize(&err)),
                None,
            ),
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let kvm_path = Path::new("/dev/kvm");
        if !kvm_path.exists() {
            return mk(
                ID,
                LABEL,
                CheckStatus::Fail,
                "anclav-vmm present but /dev/kvm is missing (enable KVM / virtualization in BIOS)".into(),
                None,
            );
        }
        match std::fs::OpenOptions::new().read(true).write(true).open(kvm_path) {
            Ok(_) => mk(
                ID,
                LABEL,
                CheckStatus::Ok,
                "anclav-vmm present and /dev/kvm is accessible".into(),
                None,
            ),
            Err(err) if err.kind() == std::io::ErrorKind::PermissionDenied => mk(
                ID,
                LABEL,
                CheckStatus::Fail,
                "anclav-vmm present but /dev/kvm permission denied".into(),
                Some("run `sudo usermod -aG kvm $USER` and log out/in to grant KVM access".into()),
            ),
            Err(err) => mk(
                ID,
                LABEL,
                CheckStatus::Fail,
                format!("anclav-vmm present but /dev/kvm could not be opened: {err}"),
                None,
            ),
        }
    }
}

/// Runs a subprocess with a strict wall-clock timeout while concurrently
/// draining stdout and stderr so full pipe buffers never deadlock.
#[cfg(target_os = "macos")]
fn run_with_timeout(
    program: &str,
    args: &[&std::ffi::OsStr],
    timeout: Duration,
) -> Result<(bool, Vec<u8>, Vec<u8>), String> {
    use std::io::Read;

    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let out_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut r) = stdout {
            let _ = r.read_to_end(&mut buf);
        }
        buf
    });
    let err_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut r) = stderr {
            let _ = r.read_to_end(&mut buf);
        }
        buf
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(INSPECT_POLL),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = out_thread.join();
                let _ = err_thread.join();
                return Err(format!("{program} timed out"));
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(err.to_string());
            }
        }
    };
    let out_bytes = out_thread.join().unwrap_or_default();
    let err_bytes = err_thread.join().unwrap_or_default();
    Ok((status.success(), out_bytes, err_bytes))
}

#[cfg(target_os = "macos")]
fn has_hypervisor_entitlement(vmm_path: &Path) -> Result<bool, String> {
    use std::ffi::OsStr;

    let args = [
        OsStr::new("-d"),
        OsStr::new("--entitlements"),
        OsStr::new("-"),
        OsStr::new("--xml"),
        vmm_path.as_os_str(),
    ];
    let (_, stdout, stderr) = run_with_timeout("codesign", &args, INSPECT_CMD_TIMEOUT)?;
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&stdout),
        String::from_utf8_lossy(&stderr)
    );
    Ok(entitlement_enabled(&combined, HYPERVISOR_ENTITLEMENT))
}

#[cfg(any(target_os = "macos", test))]
pub(super) fn entitlement_enabled(output: &str, key: &str) -> bool {
    xml_entitlement_enabled(output, key) || der_entitlement_enabled(output, key)
}

#[cfg(any(target_os = "macos", test))]
fn xml_entitlement_enabled(output: &str, key: &str) -> bool {
    let needle = format!("<key>{key}</key>");
    let mut rest = output;
    while let Some(pos) = rest.find(&needle) {
        let after = rest[pos + needle.len()..].trim_start();
        if after.starts_with("<true/>") || after.starts_with("<true />") {
            return true;
        }
        rest = after;
    }
    false
}

/// Parses macOS DER-decoded `codesign -d --entitlements -` text output:
/// `[Key] <key>` followed by `[Value]` and `[Bool] true`.
#[cfg(any(target_os = "macos", test))]
fn der_entitlement_enabled(output: &str, key: &str) -> bool {
    #[derive(Clone, Copy)]
    enum State {
        Scan,
        ExpectValue,
        ExpectBool,
    }
    let mut state = State::Scan;
    for raw in output.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(found_key) = line.strip_prefix("[Key]") {
            state = if found_key.trim() == key {
                State::ExpectValue
            } else {
                State::Scan
            };
            continue;
        }
        state = match state {
            State::ExpectValue if line == "[Value]" => State::ExpectBool,
            State::Scan | State::ExpectValue => State::Scan,
            State::ExpectBool => {
                if line
                    .strip_prefix("[Bool]")
                    .is_some_and(|b| b.trim().eq_ignore_ascii_case("true"))
                {
                    return true;
                }
                State::Scan
            }
        };
    }
    false
}

pub(super) fn check_runtime(vmm_path: &Path) -> DoctorCheck {
    const ID: &str = "runtime";
    const LABEL: &str = "Runtime (libkrun)";
    match find_libkrun(vmm_path) {
        Some(path) => mk(
            ID,
            LABEL,
            CheckStatus::Ok,
            format!("libkrun found at {}", sanitize(&path.display().to_string())),
            None,
        ),
        None => mk(
            ID,
            LABEL,
            CheckStatus::Fail,
            "libkrun library not found".into(),
            Some("expected in bundle Frameworks, LIBKRUN_DIR, or anclav-vmm rpath".into()),
        ),
    }
}

fn find_libkrun(vmm_path: &Path) -> Option<PathBuf> {
    let lib_names: &[&str] = if cfg!(target_os = "macos") {
        &["libkrun.1.dylib", "libkrun.dylib"]
    } else {
        &["libkrun.so.1", "libkrun.so"]
    };
    let mut dirs = Vec::new();
    if let Some(parent) = vmm_path.parent() {
        if let Some(contents) = parent.parent() {
            dirs.push(contents.join("Frameworks"));
        }
        dirs.push(parent.to_path_buf());
    }
    if let Some(env_dir) = std::env::var_os("LIBKRUN_DIR") {
        dirs.push(PathBuf::from(env_dir));
    }
    #[cfg(target_os = "macos")]
    if vmm_path.is_file() {
        dirs.extend(otool_rpaths(vmm_path));
        dirs.push(PathBuf::from("/opt/homebrew/lib"));
        dirs.push(PathBuf::from("/usr/local/lib"));
    }
    #[cfg(not(target_os = "macos"))]
    {
        dirs.push(PathBuf::from("/usr/lib/aarch64-linux-gnu"));
        dirs.push(PathBuf::from("/usr/lib/x86_64-linux-gnu"));
        dirs.push(PathBuf::from("/usr/lib64"));
        dirs.push(PathBuf::from("/usr/lib"));
        dirs.push(PathBuf::from("/usr/local/lib"));
    }
    for dir in dirs {
        for name in lib_names {
            let cand = dir.join(name);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn otool_rpaths(binary: &Path) -> Vec<PathBuf> {
    use std::ffi::OsStr;

    let args = [OsStr::new("-l"), binary.as_os_str()];
    let Ok((true, stdout, _)) = run_with_timeout("otool", &args, INSPECT_CMD_TIMEOUT) else {
        return Vec::new();
    };
    let mut rpaths = Vec::new();
    let mut in_rpath = false;
    for line in String::from_utf8_lossy(&stdout).lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("cmd LC_RPATH") {
            in_rpath = true;
        } else if trimmed.starts_with("cmd ") {
            in_rpath = false;
        } else if in_rpath && let Some(rest) = trimmed.strip_prefix("path ") {
            let raw = rest.split(" (offset").next().unwrap_or(rest).trim();
            if !raw.starts_with('@') && !raw.is_empty() {
                rpaths.push(PathBuf::from(raw));
            }
        }
    }
    rpaths
}
