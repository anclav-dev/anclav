//! Windows host doctor check remapping and redacted diagnostic bundle builder.

use std::fmt::Write as _;

use anclav_win_host::{KvmUnavailableReason, WinShellError, WslReadiness};
use serde_json::{Value, json};

use crate::win_app::{WinAppState, browser_transfer, ssh_config, win32_clipboard};

/// Runs daemon `run_doctor` and merges Windows host, SSH config, and browser native-host checks.
pub(crate) async fn run_doctor_windows(state: &WinAppState) -> Result<Value, WinShellError> {
    let report = state.shell.daemon_call("run_doctor".into(), json!({}), vec![]).await?;
    let daemon_ssh = state.shell.daemon_call("app_settings".into(), json!({}), vec![]).await.ok()
        .and_then(|s| s.get("ssh")?.get("writeConfig")?.as_bool());
    let readiness = state.shell.readiness();
    let (ssh_inc, ssh_entries, native_host) = tokio::task::spawn_blocking(|| {
        (ssh_config::is_windows_ssh_include_installed(), ssh_config::is_windows_ssh_entries_present(), browser_transfer::native_host_status_win().ok())
    }).await.map_err(|e| WinShellError::failed("doctor_failed", e.to_string()))?;

    let ssh_enabled = daemon_ssh.unwrap_or_else(|| {
        report.get("checks").and_then(Value::as_array)
            .and_then(|a| a.iter().find(|c| c.get("id").and_then(Value::as_str) == Some("ssh_config")))
            .and_then(|c| c.get("summary").and_then(Value::as_str)) != Some("disabled in settings")
    });
    Ok(merge_doctor_report(report, &readiness, ssh_enabled, ssh_inc, ssh_entries, native_host.as_ref()))
}

/// Builds a redacted Windows + WSL2 diagnostic bundle, copies it to the Windows clipboard, and returns it.
pub(crate) async fn copy_diagnostics_windows(state: &WinAppState) -> Result<String, WinShellError> {
    let raw = state.shell.daemon_call("copy_diagnostics".into(), json!({}), vec![]).await?;
    let daemon_report = raw.as_str().ok_or_else(|| WinShellError::failed("diagnostics_failed", "unexpected copy_diagnostics payload"))?;
    let readiness = state.shell.readiness();
    let combined = redact_windows_paths(&format!("{}\n{}", format_windows_host_section(&readiness), remap_linux_kvm_advice(daemon_report, &readiness)));
    let clip_copy = combined.clone();
    tokio::task::spawn_blocking(move || win32_clipboard::write_utf8(&clip_copy))
        .await.map_err(|e| WinShellError::failed("clipboard_failed", e.to_string()))?
        .map_err(|e| WinShellError::failed("clipboard_failed", e))?;
    Ok(combined)
}

fn readiness_label(r: &WslReadiness) -> &'static str {
    match r {
        WslReadiness::Checking => "checking", WslReadiness::Ready { .. } => "ready",
        WslReadiness::RemoteOnly { .. } => "remote_only", WslReadiness::InsecureInterop { .. } => "insecure_interop",
        WslReadiness::RebootRequired { .. } => "reboot_required", WslReadiness::WslUpdateRequired { .. } => "wsl_update_required",
        WslReadiness::EngineNotImported { .. } => "engine_not_imported", WslReadiness::WslNotInstalled { .. } => "wsl_not_installed",
        WslReadiness::Locked { .. } => "locked", WslReadiness::EngineError { .. } => "engine_error",
    }
}

fn windows_kvm_advice(readiness: &WslReadiness) -> &'static str {
    match readiness {
        WslReadiness::RemoteOnly { cause: KvmUnavailableReason::WindowsTooOld { .. }, .. } => "Windows 11 (build 22000+) is required for WSL2 nested KVM; remote VPS profiles still work",
        WslReadiness::RemoteOnly { cause: KvmUnavailableReason::UnsupportedArch { .. }, .. } => "Windows x64 (AMD64) is required for WSL2 nested KVM; remote VPS profiles still work",
        WslReadiness::RemoteOnly { cause: KvmUnavailableReason::DisabledInWslConfig, .. } => "set nestedVirtualization=true in %USERPROFILE%\\.wslconfig and run `wsl --shutdown`",
        WslReadiness::RemoteOnly { cause: KvmUnavailableReason::AmdVbsConflict, .. } => "Core Isolation (VBS) conflicts with AMD nested SVM in WSL2; disable Memory Integrity or use remote VPS profiles",
        WslReadiness::RemoteOnly { cause: KvmUnavailableReason::BiosVirtualizationDisabled, .. } => "enable Intel VT-x / AMD-V in BIOS/UEFI and ensure Windows Virtual Machine Platform is enabled",
        WslReadiness::RemoteOnly { cause: KvmUnavailableReason::PermissionDenied, .. } => "run `wsl --shutdown` and reopen anclav so WSL2 refreshes /dev/kvm permissions",
        _ => "requires Windows 11 x64 with BIOS virtualization (VT-x/AMD-V), Virtual Machine Platform, and compatible VBS/WSL2 settings",
    }
}

pub(crate) fn remap_linux_kvm_advice(text: &str, readiness: &WslReadiness) -> String {
    let advice = windows_kvm_advice(readiness);
    let mut out = text.replace("run `sudo usermod -aG kvm $USER` and log out/in to grant KVM access", advice);
    if out.contains("usermod -aG kvm") { out = out.replace("usermod -aG kvm", advice); }
    if out.contains("/dev/kvm is missing (enable KVM / virtualization in BIOS)") {
        out = out.replace("/dev/kvm is missing (enable KVM / virtualization in BIOS)", &format!("/dev/kvm is unavailable in WSL2 ({advice})"));
    }
    out
}

/// Redacts Windows usernames in `<drive>:\Users\<name>`, `<drive>:\\Users\\<name>`,
/// mixed-slash drive forms, `/mnt/<drive>/Users/<name>`, and `\Users\` / `/Users/` /
/// `\\Users\\` paths (including multi-word active Windows usernames).
pub(crate) fn redact_windows_paths(text: &str) -> String {
    let owned = active_windows_users();
    let refs: Vec<&str> = owned.iter().map(String::as_str).collect();
    redact_windows_paths_with_users(text, &refs)
}

fn active_windows_users() -> Vec<String> {
    let mut users = Vec::new();
    if let Some(profile) = std::env::var_os("USERPROFILE")
        && let Some(name) = std::path::Path::new(&profile).file_name().and_then(|n| n.to_str())
        && !name.is_empty()
    {
        users.push(name.to_owned());
    }
    if let Some(name) = std::env::var_os("USERNAME").and_then(|n| n.into_string().ok())
        && !name.is_empty()
        && !users.iter().any(|u| u.eq_ignore_ascii_case(&name))
    {
        users.push(name);
    }
    users.sort_by_key(|u| std::cmp::Reverse(u.len()));
    users
}

fn is_path_user_boundary(c: char) -> bool {
    matches!(c, '\\' | '/' | '"' | '\'' | ')' | ']' | '}' | ':' | ',' | ';' | '>') || c.is_whitespace()
}

fn match_prefix_ci(rest: &str, needle: &str) -> Option<usize> {
    if needle.is_empty() { return None; }
    if needle.is_ascii() {
        let n = needle.len();
        return rest.get(..n).filter(|head| head.eq_ignore_ascii_case(needle)).map(|_| n);
    }
    let mut r_iter = rest.char_indices();
    let mut end = 0;
    for nc in needle.chars() {
        let (idx, rc) = r_iter.next()?;
        if !rc.to_lowercase().eq(nc.to_lowercase()) { return None; }
        end = idx + rc.len_utf8();
    }
    Some(end)
}

fn redact_windows_paths_with_users(text: &str, active_users: &[&str]) -> String {
    let (mut out, mut i) = (String::with_capacity(text.len()), 0usize);
    while i < text.len() {
        if let Some(plen) = match_win_users_prefix(&text[i..]) {
            out.push_str(&text[i..i + plen]);
            let rest = &text[i + plen..];
            if rest.starts_with("<user>") {
                out.push_str("<user>");
                i += plen + "<user>".len();
                continue;
            }
            let seg = active_users.iter().find_map(|u| {
                let n = match_prefix_ci(rest, u)?;
                rest[n..].chars().next().is_none_or(is_path_user_boundary).then_some(n)
            }).unwrap_or_else(|| rest.find(is_path_user_boundary).unwrap_or(rest.len()));
            if seg > 0 { out.push_str("<user>"); }
            i += plen + seg;
            continue;
        }
        let ch = text[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn sep_len(s: &str) -> Option<usize> {
    if s.starts_with(r"\\") { Some(2) } else if s.starts_with(['\\', '/']) { Some(1) } else { None }
}

fn match_users_segment(s: &str) -> Option<usize> {
    let u = sep_len(s)?;
    if s.get(u..u + 5).is_some_and(|w| w.eq_ignore_ascii_case("users"))
        && let Some(s2) = sep_len(&s[u + 5..])
    {
        return Some(u + 5 + s2);
    }
    None
}

fn match_win_users_prefix(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    if b.len() >= 9 && b[0].is_ascii_alphabetic() && b[1] == b':'
        && let Some(tail) = match_users_segment(&s[2..])
    {
        return Some(2 + tail);
    }
    if b.len() >= 13 && s.get(..5).is_some_and(|w| w.eq_ignore_ascii_case("/mnt/"))
        && b[5].is_ascii_alphabetic()
        && let Some(tail) = match_users_segment(&s[6..])
    {
        return Some(6 + tail);
    }
    match_users_segment(s)
}

fn format_windows_host_section(r: &WslReadiness) -> String {
    let mut out = format!("=== Windows host ===\nreadiness: {}\n", readiness_label(r));
    if let Some(h) = r.host_summary() {
        let _ = writeln!(out, "windows_build: {}\narch: {}\nhypervisor: {:?}\nvbs: {:?}", h.windows_build, h.host_arch, h.hypervisor_present, h.vbs_running);
        if let Some(wsl) = h.wsl_version.as_deref() { let _ = writeln!(out, "wsl_version: {wsl}"); }
    }
    if let Some(p) = r.probe() {
        let _ = writeln!(out, "wsl2_kernel: {}\nkvm: {:?}\ninterop_blocked: {}", p.kernel, p.kvm, p.interop_blocked);
    }
    out
}

fn build_windows_host_check(r: &WslReadiness) -> Value {
    let status = match r {
        WslReadiness::Ready { .. } => "ok",
        WslReadiness::RemoteOnly { .. } | WslReadiness::Checking | WslReadiness::EngineNotImported { .. } | WslReadiness::Locked { .. } => "warn",
        WslReadiness::InsecureInterop { .. } | WslReadiness::RebootRequired { .. } | WslReadiness::WslUpdateRequired { .. }
        | WslReadiness::WslNotInstalled { .. } | WslReadiness::EngineError { .. } => "fail",
    };
    let mut parts = Vec::new();
    if let Some(h) = r.host_summary() {
        if h.windows_build > 0 { parts.push(format!("Windows build {} ({})", h.windows_build, h.host_arch)); }
        else if !h.host_arch.is_empty() { parts.push(h.host_arch.clone()); }
        if let Some(hv) = h.hypervisor_present { parts.push(format!("hypervisor {}", if hv { "active" } else { "off" })); }
        if let Some(vbs) = h.vbs_running { parts.push(format!("VBS {}", if vbs { "on" } else { "off" })); }
    }
    if let Some(p) = r.probe() { parts.push(format!("WSL2 {}", p.kernel)); }
    let summary = if parts.is_empty() { format!("WSL2 engine: {}", readiness_label(r)) } else { parts.join(", ") };
    let detail = r.diagnostic_summary().checks.into_iter().map(|c| format!("{}: {}", c.label, c.detail)).collect::<Vec<_>>().join("; ");
    let detail = if detail.is_empty() { summary.clone() } else { detail };
    json!({ "id": "windows_host", "title": "Windows host & WSL2", "status": status, "summary": redact_windows_paths(&summary), "detail": redact_windows_paths(&detail) })
}

fn build_ssh_check(enabled: bool, include_ok: bool, entries_ok: bool) -> Value {
    if !enabled {
        return json!({ "id": "ssh_config", "title": "SSH config integration", "status": "ok", "summary": "disabled in settings", "detail": "disabled in settings" });
    }
    if include_ok && entries_ok {
        let msg = r"enabled; %USERPROFILE%\.ssh\config Include line and ssh_config file valid";
        return json!({ "id": "ssh_config", "title": "SSH config integration", "status": "ok", "summary": msg, "detail": msg });
    }
    let msg = if include_ok { r"enabled in settings, but %LOCALAPPDATA%\anclav\ssh_config is missing" }
        else { r"enabled in settings, but Include line is missing from %USERPROFILE%\.ssh\config" };
    json!({ "id": "ssh_config", "title": "SSH config integration", "status": "warn", "summary": msg, "detail": msg, "fixAction": "enable_ssh" })
}

fn build_browser_check(native_host: Option<&Value>) -> Value {
    let Some(browsers) = native_host.and_then(|v| v.get("browsers")).and_then(Value::as_array) else {
        let msg = "native-host status unavailable on Windows";
        return json!({ "id": "browser_extension", "title": "Browser extension", "status": "warn", "summary": msg, "detail": msg, "fixAction": "open_integrations" });
    };
    let (mut valid, mut broken) = (Vec::new(), Vec::new());
    for b in browsers {
        let label = b.get("label").and_then(Value::as_str).unwrap_or("browser");
        if b.get("installed").and_then(Value::as_bool) == Some(true) {
            if b.get("validWrapper").and_then(Value::as_bool) == Some(true) { valid.push(label); } else { broken.push(label); }
        }
    }
    if !broken.is_empty() {
        let msg = format!("stale or invalid native-host manifest for {}", broken.join(", "));
        return json!({ "id": "browser_extension", "title": "Browser extension", "status": "warn", "summary": msg, "detail": msg, "fixAction": "open_integrations" });
    }
    let msg = if valid.is_empty() { "native-host manifest not installed (optional)".to_owned() } else { format!("native-host installed for {}", valid.join(", ")) };
    json!({ "id": "browser_extension", "title": "Browser extension", "status": "ok", "summary": msg, "detail": msg })
}

fn merge_doctor_report(mut report: Value, r: &WslReadiness, ssh_on: bool, ssh_inc: bool, ssh_ent: bool, nh: Option<&Value>) -> Value {
    let (mut checks, mut saw_ssh, mut saw_browser) = (vec![build_windows_host_check(r)], false, false);
    if let Some(arr) = report.get_mut("checks").and_then(Value::as_array_mut) {
        for mut item in std::mem::take(arr) {
            match item.get("id").and_then(Value::as_str) {
                Some("ssh_config") => { saw_ssh = true; checks.push(build_ssh_check(ssh_on, ssh_inc, ssh_ent)); continue; }
                Some("browser_extension") => { saw_browser = true; checks.push(build_browser_check(nh)); continue; }
                _ => {}
            }
            if let Some(obj) = item.as_object_mut() {
                for key in ["summary", "detail"] {
                    if let Some(t) = obj.get(key).and_then(Value::as_str) {
                        obj.insert(key.to_owned(), Value::String(redact_windows_paths(&remap_linux_kvm_advice(t, r))));
                    }
                }
            }
            checks.push(item);
        }
    }
    if !saw_ssh { checks.push(build_ssh_check(ssh_on, ssh_inc, ssh_ent)); }
    if !saw_browser { checks.push(build_browser_check(nh)); }
    let ok = !checks.iter().any(|c| c.get("status").and_then(Value::as_str) == Some("fail"));
    json!({ "ok": ok, "checks": checks })
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use anclav_win_host::{CpuVirt, EngineProbe, HostSummary, KvmStatus};
    use super::*;

    fn sample_remote_only(cause: KvmUnavailableReason) -> WslReadiness {
        WslReadiness::RemoteOnly {
            probe: EngineProbe { arch: "x86_64".into(), kernel: "6.6.87.2-microsoft-standard-WSL2".into(), cpu_virt: CpuVirt::None, kvm: KvmStatus::Missing, fuse_rw: true, interop_blocked: true, engine_version: "0.4.0".into(), bundle_sha256: None },
            cause,
            host: Some(HostSummary { windows_build: 26100, host_arch: "AMD64".into(), hypervisor_present: Some(true), vbs_running: Some(true), wsl_version: Some("2.4.13".into()), ..HostSummary::default() }),
        }
    }

    #[test]
    fn remaps_linux_kvm_advice_to_windows_wsl2_guidance() {
        let amd = sample_remote_only(KvmUnavailableReason::AmdVbsConflict);
        let mapped = remap_linux_kvm_advice("run `sudo usermod -aG kvm $USER` and log out/in to grant KVM access", &amd);
        assert!(!mapped.contains("usermod") && mapped.contains("VBS") && mapped.contains("AMD"));
        let win10 = sample_remote_only(KvmUnavailableReason::WindowsTooOld { build: 19045 });
        let missing = remap_linux_kvm_advice("anclav-vmm present but /dev/kvm is missing (enable KVM / virtualization in BIOS)", &win10);
        assert!(missing.contains("Windows 11") && !missing.contains("usermod"));
    }

    #[test]
    fn redacts_windows_user_paths_across_drive_slash_and_wsl_mount_forms() {
        let raw = r"Failed at C:\Users\Bob.Dev\AppData\Local\anclav and c:/users/alice/code plus /mnt/c/Users/carol/repo with /dev/kvm";
        let clean = redact_windows_paths(raw);
        assert!(!clean.contains("Bob.Dev") && !clean.contains("alice") && !clean.contains("carol"), "{clean}");
        assert!(clean.contains(r"C:\Users\<user>\AppData\Local\anclav") && clean.contains("c:/users/<user>/code") && clean.contains("/mnt/c/Users/<user>/repo") && clean.contains("/dev/kvm"));
    }

    #[test]
    fn redacts_escaped_mixed_slash_and_multiword_active_windows_usernames() {
        let escaped = redact_windows_paths_with_users(r"C:\\Users\\Alice\\file and C:\Users/Alice\file", &[]);
        assert_eq!(escaped, r"C:\\Users\\<user>\\file and C:\Users/<user>\file");
        let multi = redact_windows_paths_with_users(
            r"Path C:\Users\Jane Doe\AppData\Local\anclav and \\Users\\jane doe\\ssh and /Users/JANE DOE/cfg and C:\Users\Jane Doe: denied {C:\Users\Jane Doe} <C:\Users\Jane Doe> <C:\Users\Alice>",
            &["Jane Doe"],
        );
        assert!(!multi.contains("Jane") && !multi.contains("Doe") && !multi.contains("jane") && !multi.contains("doe") && !multi.contains("Alice"), "{multi}");
        assert_eq!(multi, r"Path C:\Users\<user>\AppData\Local\anclav and \\Users\\<user>\\ssh and /Users/<user>/cfg and C:\Users\<user>: denied {C:\Users\<user>} <C:\Users\<user>> <C:\Users\<user>>");
        assert_eq!(redact_windows_paths_with_users(&multi, &["Jane Doe"]), multi);
    }

    #[test]
    fn merges_doctor_report_with_windows_host_ssh_and_browser_checks() {
        let r = sample_remote_only(KvmUnavailableReason::BiosVirtualizationDisabled);
        let daemon = json!({ "ok": false, "checks": [
            { "id": "hypervisor", "title": "Hypervisor & permissions", "status": "fail", "summary": "denied", "detail": "run `sudo usermod -aG kvm $USER` and log out/in to grant KVM access" },
            { "id": "ssh_config", "title": "SSH config integration", "status": "warn", "summary": "missing", "detail": "missing" },
            { "id": "browser_extension", "title": "Browser extension", "status": "warn", "summary": "missing", "detail": "missing" }
        ]});
        let nh = json!({ "browsers": [{ "id": "chrome", "label": "Google Chrome", "installed": true, "validWrapper": true }] });
        let merged = merge_doctor_report(daemon, &r, true, true, true, Some(&nh));
        let checks = merged["checks"].as_array().expect("checks");
        assert_eq!(merged["ok"], Value::Bool(false));
        assert_eq!(checks[0]["id"], "windows_host");
        assert!(checks[0]["summary"].as_str().expect("s").contains("26100") && !checks[1]["detail"].as_str().expect("d").contains("usermod"));
        assert_eq!(checks[2]["status"], "ok");
        assert!(checks[3]["status"] == "ok" && checks[3]["summary"].as_str().expect("s").contains("Google Chrome"));
    }
}
