//! Pure parsers for Windows host CIM JSON, `.wslconfig`, `wsl.exe` output, and inside-WSL probes.

use std::io::Read as _;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::diag::{CpuVirt, EngineProbe, KvmStatus};

const MAX_WSLCONFIG_BYTES: u64 = 64 * 1024;

/// JSON payload produced by the single `PowerShell` CIM host probe on Windows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CimProbeOutput {
    #[serde(default)]
    pub build: Option<u32>,
    #[serde(default)]
    pub cpu_vendor: Option<String>,
    #[serde(default)]
    pub virt_fw: Option<bool>,
    #[serde(default)]
    pub hypervisor: Option<bool>,
    #[serde(default)]
    pub vbs: Option<bool>,
    #[serde(default)]
    pub vmp: Option<bool>,
}

/// Parses the JSON emitted by the Windows CIM probe (tolerating BOM/whitespace and missing fields).
pub fn parse_cim_probe_json(raw: &str) -> Option<CimProbeOutput> {
    let cleaned = raw.trim().trim_start_matches('\u{feff}').trim();
    if cleaned.is_empty() {
        return None;
    }
    serde_json::from_str::<CimProbeOutput>(cleaned).ok()
}

/// Normalizes `Win32_Processor.Manufacturer` strings into clean vendor labels.
pub fn normalize_cpu_vendor(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("amd") {
        Some("AMD".to_owned())
    } else if lower.contains("intel") {
        Some("Intel".to_owned())
    } else if lower.contains("qualcomm") {
        Some("Qualcomm".to_owned())
    } else {
        Some(trimmed.to_owned())
    }
}

/// Returns `true` if `%USERPROFILE%\.wslconfig` explicitly sets `nestedVirtualization=false`
/// under `[wsl2]`.
pub fn parse_wslconfig_nested_disabled(content: &str) -> bool {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let mut in_wsl2 = false;
    let mut disabled = false;
    for raw_line in content.lines() {
        let line = raw_line
            .trim_start_matches('\u{feff}')
            .split(['#', ';'])
            .next()
            .unwrap_or("")
            .trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let section = line[1..line.len() - 1].trim();
            in_wsl2 = section.eq_ignore_ascii_case("wsl2");
            continue;
        }
        if !in_wsl2 {
            continue;
        }
        if let Some((key, val)) = line.split_once('=')
            && key.trim().eq_ignore_ascii_case("nestedVirtualization")
        {
            let v = val.trim();
            if v.eq_ignore_ascii_case("false") || v == "0" {
                disabled = true;
            } else if v.eq_ignore_ascii_case("true") || v == "1" {
                disabled = false;
            }
        }
    }
    disabled
}

/// Reads `%USERPROFILE%\.wslconfig` (capped at 64 KiB), decoding UTF-8 (with or
/// without BOM), legacy single-byte encodings (lossy UTF-8), and `PowerShell`
/// 5.1 UTF-16LE, and returns whether `[wsl2]` disables `nestedVirtualization`.
pub fn read_wslconfig_nested_disabled(path: &Path) -> bool {
    if !crate::vault_key::is_safe_regular_file(path) { return false; }
    let Ok(file) = std::fs::File::open(path) else { return false; };
    let mut raw = Vec::new();
    if file.take(MAX_WSLCONFIG_BYTES).read_to_end(&mut raw).is_err() {
        return false;
    }
    let decoded = if raw.starts_with(&[0xFF, 0xFE])
        || (raw.len().is_multiple_of(2) && raw.contains(&0))
    {
        decode_wsl_output(&raw)
    } else {
        String::from_utf8_lossy(&raw).into_owned()
    };
    parse_wslconfig_nested_disabled(&decoded)
}

/// Decodes output from `wsl.exe --list --quiet`, handling both UTF-16LE (default on
/// Windows when `WSL_UTF8` is unset) and UTF-8.
pub fn parse_wsl_list_quiet(raw: &[u8]) -> Vec<String> {
    let text = decode_wsl_output(raw);
    text.lines()
        .map(|l| l.trim().trim_start_matches('\u{feff}'))
        .filter(|l| !l.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

/// Parses the first version line of `wsl --version` across any Windows display language.
pub fn parse_wsl_version(raw: &[u8]) -> Option<String> {
    let text = decode_wsl_output(raw);
    for raw_line in text.lines() {
        let line = raw_line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() {
            continue;
        }
        let rhs = line
            .split_once(':')
            .or_else(|| line.split_once('\u{ff1a}'))
            .map(|(_, v)| v.trim())?;
        let token = rhs.split_whitespace().next()?;
        if token.starts_with(|c: char| c.is_ascii_digit())
            && token.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        {
            return Some(token.to_owned());
        }
        return None;
    }
    None
}

/// Classifies `wsl --version` output, detecting legacy inbox WSL when `--version` is unsupported.
pub fn parse_wsl_version_output(success: bool, stdout: &[u8], stderr: &[u8]) -> Option<String> {
    if success {
        return parse_wsl_version(stdout);
    }
    let combined = format!(
        "{}\n{}",
        decode_wsl_output(stdout),
        decode_wsl_output(stderr)
    );
    let lower = combined.to_ascii_lowercase();
    if lower.contains("invalid command line option")
        || lower.contains("--set-default-version")
        || (lower.contains("--list") && lower.contains("--import"))
    {
        return Some("legacy".to_owned());
    }
    None
}

/// Returns `true` for legacy inbox WSL, WSL1 (`"1"`), or pre-1.0 preview WSL (`0.x.y`).
pub fn is_wsl_version_outdated(version: &str) -> bool {
    let v = version.trim();
    if v.is_empty() || v.eq_ignore_ascii_case("legacy") || v == "1" {
        return true;
    }
    let mut parts = v.split('.');
    let Some(major) = parts.next().and_then(|s| s.parse::<u32>().ok()) else {
        return false;
    };
    major == 0
}

pub(crate) fn decode_wsl_output(raw: &[u8]) -> String {
    if raw.len() >= 2 && raw[0] == 0xFF && raw[1] == 0xFE {
        return decode_utf16le(&raw[2..]);
    }
    // WSL without WSL_UTF8 emits UTF-16LE (often without BOM): Cyrillic/CJK
    // text has non-zero high bytes, so detect UTF-16LE whenever even-length
    // bytes contain any NUL byte or fail strict UTF-8 validation.
    if raw.len() >= 2
        && raw.len().is_multiple_of(2)
        && (raw.contains(&0) || std::str::from_utf8(raw).is_err())
    {
        return decode_utf16le(raw);
    }
    String::from_utf8_lossy(raw).into_owned()
}

fn decode_utf16le(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    String::from_utf16_lossy(&units)
}

/// Returns `true` if `/etc/wsl.conf` explicitly sets `enabled=false` under `[interop]`.
pub fn parse_wsl_conf_interop_disabled(content: &str) -> bool {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let mut in_interop = false;
    let mut disabled = false;
    for raw_line in content.lines() {
        let line = raw_line
            .trim_start_matches('\u{feff}')
            .split(['#', ';'])
            .next()
            .unwrap_or("")
            .trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let section = line[1..line.len() - 1].trim();
            in_interop = section.eq_ignore_ascii_case("interop");
            continue;
        }
        if !in_interop {
            continue;
        }
        if let Some((key, val)) = line.split_once('=')
            && key.trim().eq_ignore_ascii_case("enabled")
        {
            let v = val.trim();
            disabled = v.eq_ignore_ascii_case("false") || v == "0";
        }
    }
    disabled
}

/// Parses key=value probe lines emitted by the inside-WSL probe command.
pub fn parse_probe_output(text: &str) -> EngineProbe {
    let mut arch = String::new();
    let mut kernel = String::new();
    let mut cpu_virt = CpuVirt::None;
    let mut kvm = KvmStatus::Missing;
    let mut fuse_rw = false;
    let mut interop_blocked = false;
    let mut interop_env_unset = false;
    let mut in_wsl_conf = false;
    let mut saw_wsl_conf = false;
    let mut wsl_conf = String::new();
    let mut engine_version = String::new();
    let mut bundle_sha256 = None;

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed == "WSL_CONF_BEGIN" {
            in_wsl_conf = true;
            saw_wsl_conf = true;
            continue;
        }
        if in_wsl_conf {
            if let Some(prefix) = line.trim_end().strip_suffix("WSL_CONF_END") {
                if !prefix.trim().is_empty() {
                    wsl_conf.push_str(prefix);
                    wsl_conf.push('\n');
                }
                in_wsl_conf = false;
            } else {
                wsl_conf.push_str(line);
                wsl_conf.push('\n');
            }
            continue;
        }
        if trimmed == "WSL_CONF_END" {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        let v = v.trim();
        match k.trim() {
            "ARCH" => v.clone_into(&mut arch),
            "KERNEL" => v.clone_into(&mut kernel),
            "CPU_VIRT" => {
                cpu_virt = match v {
                    "intel-vmx" => CpuVirt::IntelVmx,
                    "amd-svm" => CpuVirt::AmdSvm,
                    _ => CpuVirt::None,
                };
            }
            "KVM" => {
                kvm = match v {
                    "rw" => KvmStatus::ReadWrite,
                    "no-perm" => KvmStatus::PermissionDenied,
                    _ => KvmStatus::Missing,
                };
            }
            "FUSE" => fuse_rw = v == "rw",
            "INTEROP" => interop_blocked = v == "blocked",
            "INTEROP_ENV" => interop_env_unset = v == "unset",
            "VERSION" => v.clone_into(&mut engine_version),
            "BUNDLE_SHA" => {
                bundle_sha256 = (!v.is_empty() && v != "none").then(|| v.to_owned());
            }
            _ => {}
        }
    }
    if saw_wsl_conf {
        interop_blocked = interop_env_unset && parse_wsl_conf_interop_disabled(&wsl_conf);
    }

    EngineProbe {
        arch,
        kernel,
        cpu_virt,
        kvm,
        fuse_rw,
        interop_blocked,
        engine_version,
        bundle_sha256,
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
#[path = "diag_parse_tests.rs"]
mod tests;
