//! Native Windows discovery and direct `.exe` launch for allowlisted external
//! editors and AI coding managers (VS Code, Cursor, Windsurf, `VSCodium`, Kiro,
//! Antigravity, Zed, Claude Desktop, `OpenCode`).
//!
//! Searches only fixed safe Windows installation roots (`%LOCALAPPDATA%`,
//! `%ProgramFiles%`, `%ProgramFiles(x86)%`, `%USERPROFILE%`), strictly
//! validates `profile_id`, `ssh_alias`, and POSIX `guest_path`, percent-encodes
//! paths per RFC 3986, and invokes `.exe` binaries directly via `Command::new`
//! with explicit argument arrays (zero `cmd.exe` interpolation).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anclav_win_host::WinShellError;
use serde::Serialize;
use serde_json::{Value, json};

use crate::win_app::WinAppState;
use crate::win_app::os_ops::reject_windows_reparse;
use crate::win_app::ssh_config;

const MAX_GUEST_PATH_BYTES: usize = 4096;
const MAX_ID_LEN: usize = 128;

/// RFC 3986 percent-encoding set for POSIX paths, preserving `/`.
const RFC3986_PATH: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC
    .remove(b'/').remove(b'-').remove(b'.').remove(b'_').remove(b'~');

/// Category of an allowlisted external app matching `apps/desktop/src/external_apps.rs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ExternalAppKind { Manager, Editor }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RemoteLaunch { VsCode, Zed, None }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SearchRoot { LocalAppData, ProgramFiles, ProgramFilesX86, UserProfile }

#[derive(Debug, Clone, Copy)]
struct WinAppSpec {
    id: &'static str,
    title: &'static str,
    kind: ExternalAppKind,
    direct_remote: bool,
    launch: RemoteLaunch,
    candidates: &'static [(SearchRoot, &'static str)],
}

impl WinAppSpec {
    const fn manager(id: &'static str, title: &'static str, candidates: &'static [(SearchRoot, &'static str)]) -> Self {
        Self { id, title, kind: ExternalAppKind::Manager, direct_remote: false, launch: RemoteLaunch::None, candidates }
    }
    const fn vscode(id: &'static str, title: &'static str, candidates: &'static [(SearchRoot, &'static str)]) -> Self {
        Self { id, title, kind: ExternalAppKind::Editor, direct_remote: true, launch: RemoteLaunch::VsCode, candidates }
    }
    const fn zed(id: &'static str, title: &'static str, candidates: &'static [(SearchRoot, &'static str)]) -> Self {
        Self { id, title, kind: ExternalAppKind::Editor, direct_remote: true, launch: RemoteLaunch::Zed, candidates }
    }
}

const CATALOG: &[WinAppSpec] = &[
    WinAppSpec::manager("opencode", "OpenCode", &[(SearchRoot::LocalAppData, r"Programs\OpenCode\OpenCode.exe"), (SearchRoot::UserProfile, r".opencode\bin\opencode.exe"), (SearchRoot::UserProfile, r".cargo\bin\opencode.exe"), (SearchRoot::LocalAppData, r"Microsoft\WinGet\Links\opencode.exe")]),
    WinAppSpec::manager("claude", "Claude Desktop", &[(SearchRoot::LocalAppData, r"AnthropicClaude\claude.exe"), (SearchRoot::LocalAppData, r"Programs\Claude\Claude.exe"), (SearchRoot::LocalAppData, r"Programs\claude-desktop\Claude.exe"), (SearchRoot::ProgramFiles, r"Claude\Claude.exe")]),
    WinAppSpec::vscode("antigravity", "Antigravity", &[(SearchRoot::LocalAppData, r"Programs\Antigravity\Antigravity.exe"), (SearchRoot::ProgramFiles, r"Antigravity\Antigravity.exe"), (SearchRoot::ProgramFilesX86, r"Antigravity\Antigravity.exe")]),
    WinAppSpec::vscode("cursor", "Cursor", &[(SearchRoot::LocalAppData, r"Programs\cursor\Cursor.exe"), (SearchRoot::LocalAppData, r"Programs\Cursor\Cursor.exe"), (SearchRoot::ProgramFiles, r"Cursor\Cursor.exe")]),
    WinAppSpec::vscode("windsurf", "Windsurf", &[(SearchRoot::LocalAppData, r"Programs\Windsurf\Windsurf.exe"), (SearchRoot::LocalAppData, r"Programs\windsurf\Windsurf.exe"), (SearchRoot::ProgramFiles, r"Windsurf\Windsurf.exe")]),
    WinAppSpec::vscode("kiro", "Kiro", &[(SearchRoot::LocalAppData, r"Programs\Kiro\Kiro.exe"), (SearchRoot::ProgramFiles, r"Kiro\Kiro.exe")]),
    WinAppSpec::vscode("vscode", "VS Code", &[(SearchRoot::LocalAppData, r"Programs\Microsoft VS Code\Code.exe"), (SearchRoot::ProgramFiles, r"Microsoft VS Code\Code.exe"), (SearchRoot::ProgramFilesX86, r"Microsoft VS Code\Code.exe")]),
    WinAppSpec::vscode("vscodium", "VSCodium", &[(SearchRoot::LocalAppData, r"Programs\VSCodium\VSCodium.exe"), (SearchRoot::ProgramFiles, r"VSCodium\VSCodium.exe"), (SearchRoot::ProgramFilesX86, r"VSCodium\VSCodium.exe")]),
    WinAppSpec::zed("zed", "Zed", &[(SearchRoot::LocalAppData, r"Programs\Zed\Zed.exe"), (SearchRoot::LocalAppData, r"Zed\Zed.exe"), (SearchRoot::ProgramFiles, r"Zed\Zed.exe")]),
];

/// An allowlisted external app as the UI displays it (exact camelCase schema).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalAppView {
    pub id: &'static str,
    pub title: &'static str,
    pub kind: ExternalAppKind,
    pub installed: bool,
    pub direct_remote: bool,
    pub cli_available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_data_url: Option<String>,
}

/// Outcome of connecting a profile to an allowlisted external app.
#[expect(clippy::struct_excessive_bools, reason = "independent IPC result flags")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectExternalResult {
    pub ssh_alias: String,
    pub guest_path: String,
    pub ssh_enabled: bool,
    pub launched: bool,
    pub direct_remote: bool,
    pub cli_available: bool,
}

#[derive(Debug, Clone, Default)]
struct WinAppRoots { local_app_data: Option<PathBuf>, program_files: Option<PathBuf>, program_files_x86: Option<PathBuf>, user_profile: Option<PathBuf> }

impl WinAppRoots {
    fn host() -> Self {
        let user_profile = std::env::var_os("USERPROFILE").map(PathBuf::from);
        let local_app_data = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
            .or_else(|| user_profile.as_ref().map(|u| u.join(r"AppData\Local")));
        Self { local_app_data, program_files: std::env::var_os("ProgramFiles").map(PathBuf::from), program_files_x86: std::env::var_os("ProgramFiles(x86)").map(PathBuf::from), user_profile }
    }
    fn resolve(&self, root: SearchRoot) -> Option<&Path> {
        match root {
            SearchRoot::LocalAppData => self.local_app_data.as_deref(),
            SearchRoot::ProgramFiles => self.program_files.as_deref(),
            SearchRoot::ProgramFilesX86 => self.program_files_x86.as_deref(),
            SearchRoot::UserProfile => self.user_profile.as_deref(),
        }
    }
}

fn external_app_err(why: &'static str, name: Option<&str>) -> WinShellError {
    let params = name.map_or_else(|| json!({ "why": why }), |n| json!({ "why": why, "name": n }));
    WinShellError { kind: "invalid".into(), code: "externalApp".into(), params }
}

fn find_app(app_id: &str) -> Result<&'static WinAppSpec, WinShellError> {
    CATALOG.iter().find(|s| s.id == app_id).ok_or_else(|| external_app_err("unknown", None))
}

fn find_installed_binary(spec: &WinAppSpec, roots: &WinAppRoots) -> Option<PathBuf> {
    spec.candidates.iter().find_map(|(root, rel)| {
        let path = roots.resolve(*root)?.join(rel.replace('\\', std::path::MAIN_SEPARATOR_STR));
        let safe = validate_launch_exe(&path, roots.local_app_data.as_deref()).ok()?;
        safe.is_file().then_some(safe)
    })
}

fn is_direct_exe(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
}

fn list_in(roots: &WinAppRoots) -> Vec<ExternalAppView> {
    CATALOG.iter().map(|spec| {
        let found = find_installed_binary(spec, roots);
        ExternalAppView {
            id: spec.id, title: spec.title, kind: spec.kind, installed: found.is_some(),
            direct_remote: spec.direct_remote, cli_available: spec.id == "opencode" && found.is_some(),
            icon_data_url: None,
        }
    }).collect()
}

/// Lists allowlisted Windows external editors and AI coding managers.
pub fn list_external_apps() -> Vec<ExternalAppView> {
    list_in(&WinAppRoots::host())
}

fn validate_identifier(raw: &str, label: &str) -> Result<(), WinShellError> {
    let ok = !raw.is_empty() && raw.len() <= MAX_ID_LEN && !raw.starts_with('-')
        && raw.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
    if !ok { return Err(WinShellError::failed("invalid_identifier", format!("invalid {label}"))); }
    Ok(())
}

/// Validates and normalizes an absolute POSIX path inside the guest, or falls
/// back to `/home/<default_user>` (or `/root` for `root`) when omitted/empty.
fn resolve_guest_path(guest_path: Option<&str>, default_user: &str) -> Result<String, WinShellError> {
    let raw = match guest_path {
        Some(p) if !p.is_empty() => p,
        _ if default_user == "root" => return Ok("/root".to_owned()),
        _ => return Ok(format!("/home/{default_user}")),
    };
    if raw.len() > MAX_GUEST_PATH_BYTES || !raw.starts_with('/') || raw.chars().any(char::is_control) {
        return Err(external_app_err("invalidPath", None));
    }
    let mut segments = Vec::new();
    for seg in raw.split('/') {
        if seg == ".." { return Err(external_app_err("invalidPath", None)); }
        if !seg.is_empty() && seg != "." { segments.push(seg); }
    }
    Ok(if segments.is_empty() { "/".to_owned() } else { format!("/{}", segments.join("/")) })
}

/// Percent-encodes every path segment per RFC 3986 while preserving `/`.
fn percent_encode_path(path: &str) -> String {
    percent_encoding::utf8_percent_encode(path, RFC3986_PATH).to_string()
}

fn launch_args(spec: &WinAppSpec, ssh_alias: &str, guest_path: &str) -> Result<Vec<String>, WinShellError> {
    validate_identifier(ssh_alias, "ssh alias")?;
    let encoded = percent_encode_path(guest_path);
    match spec.launch {
        RemoteLaunch::VsCode => Ok(vec!["--folder-uri".to_owned(), format!("vscode-remote://ssh-remote+{ssh_alias}{encoded}")]),
        RemoteLaunch::Zed => Ok(vec![format!("zed://ssh/{ssh_alias}{encoded}")]),
        RemoteLaunch::None => Ok(Vec::new()),
    }
}

fn is_safe_guest_user(u: &str) -> bool {
    !u.is_empty() && u.len() <= MAX_ID_LEN && !u.starts_with('-') && u != "." && u != ".."
        && !u.chars().any(|c| c.is_control() || c.is_whitespace() || c == '/')
}

fn extract_bundle_ssh_user(raw: &Value, profile_id: &str) -> Option<String> {
    let items = raw.as_array().or_else(|| raw.get("profiles").and_then(Value::as_array))?;
    items.iter().find(|it| it.get("id").and_then(Value::as_str) == Some(profile_id))
        .and_then(|it| it.get("user").and_then(Value::as_str))
        .map(str::trim).filter(|u| is_safe_guest_user(u)).map(str::to_owned)
}

fn norm_win_path(path: &Path) -> String {
    let raw = path.to_string_lossy();
    raw.strip_prefix(r"\\?\").unwrap_or(&raw).replace('/', "\\").trim_end_matches('\\').to_ascii_lowercase()
}

fn path_is_inside_ci(path: &Path, dir: &Path) -> bool {
    let (p, d) = (norm_win_path(path), norm_win_path(dir));
    !d.is_empty() && p.starts_with(&d) && p.as_bytes().get(d.len()) == Some(&b'\\')
}

fn validate_launch_exe(exe: &Path, local_app_data: Option<&Path>) -> Result<PathBuf, WinShellError> {
    crate::win_app::win32_fs::validate_win_path_lexical(exe)
        .map_err(|e| WinShellError::failed("invalid_path", e))?;
    if !is_direct_exe(exe) { return Err(WinShellError::failed("invalid_path", "target is not an .exe")); }
    if let Some(local) = local_app_data {
        let links = local.join("Microsoft").join("WinGet").join("Links");
        if exe.parent().is_some_and(|p| norm_win_path(p) == norm_win_path(&links)) {
            reject_windows_reparse(&links)?;
            let meta = std::fs::symlink_metadata(exe)
                .map_err(|e| WinShellError::failed("invalid_path", e.to_string()))?;
            if meta.file_type().is_symlink() {
                let pkgs = local.join("Microsoft").join("WinGet").join("Packages");
                reject_windows_reparse(&pkgs)?;
                let raw = std::fs::read_link(exe)
                    .map_err(|e| WinShellError::failed("invalid_path", e.to_string()))?;
                let target = if raw.is_absolute() { raw } else { links.join(raw) };
                crate::win_app::win32_fs::validate_win_path_lexical(&target)
                    .map_err(|e| WinShellError::failed("invalid_path", e))?;
                if !is_direct_exe(&target) || !path_is_inside_ci(&target, &pkgs) {
                    return Err(WinShellError::failed("invalid_path", "WinGet link target outside WinGet Packages"));
                }
                reject_windows_reparse(&target)?;
                return Ok(target);
            }
            reject_windows_reparse(exe)?;
            return Ok(exe.to_path_buf());
        }
    }
    reject_windows_reparse(exe)?;
    Ok(exe.to_path_buf())
}

fn spawn_exe_detached(exe: &Path, args: &[String], title: &str) -> Result<(), WinShellError> {
    let local = WinAppRoots::host().local_app_data;
    let safe_exe = validate_launch_exe(exe, local.as_deref())?;
    let child = Command::new(&safe_exe)
        .args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .spawn().map_err(|_| external_app_err("launchFailed", Some(title)))?;
    drop(child);
    Ok(())
}

/// Auto-enables Windows SSH host entries and connects a profile to an allowlisted
/// Windows editor or AI coding manager via direct `.exe` invocation.
#[allow(clippy::needless_pass_by_value)]
pub async fn connect_external_app(
    state: &WinAppState,
    profile_id: String,
    app_id: String,
    guest_path: Option<String>,
) -> Result<ConnectExternalResult, WinShellError> {
    validate_identifier(&profile_id, "profile_id")?;
    let spec = find_app(&app_id)?;
    let detail = state.shell.daemon_call("get_profile".into(), json!({ "id": profile_id }), vec![]).await?;
    let ssh_alias = detail.get("sshAlias").and_then(Value::as_str)
        .map_or_else(|| format!("anclav-{profile_id}"), str::to_owned);
    validate_identifier(&ssh_alias, "ssh alias")?;
    let active_user = if guest_path.as_deref().is_some_and(|p| !p.is_empty()) {
        String::new()
    } else {
        let bundle_user = state.shell.internal_daemon_call("__win_ssh_sync_bundle".into(), json!({})).await.ok()
            .and_then(|raw| extract_bundle_ssh_user(&raw, &profile_id));
        bundle_user.or_else(|| {
            detail.get("device").and_then(|d| d.get("user")).and_then(Value::as_str)
                .map(str::trim).filter(|u| is_safe_guest_user(u)).map(str::to_owned)
        }).unwrap_or_else(|| "dev".to_owned())
    };
    let resolved_path = resolve_guest_path(guest_path.as_deref(), &active_user)?;

    let found = tokio::task::spawn_blocking(move || find_installed_binary(spec, &WinAppRoots::host()))
        .await.map_err(|e| WinShellError::failed("external_app_failed", e.to_string()))?;
    let cli_available = spec.id == "opencode" && found.is_some();
    if spec.direct_remote && !found.as_deref().is_some_and(is_direct_exe) {
        return Err(external_app_err("notInstalled", Some(spec.title)));
    }

    ssh_config::set_ssh_config(state, true).await?;

    let args = launch_args(spec, &ssh_alias, &resolved_path)?;
    let launched = match found {
        Some(exe) if is_direct_exe(&exe) => {
            let title = spec.title;
            tokio::task::spawn_blocking(move || spawn_exe_detached(&exe, &args, title))
                .await.map_err(|e| WinShellError::failed("external_app_failed", e.to_string()))??;
            true
        }
        _ => false,
    };

    Ok(ConnectExternalResult {
        ssh_alias, guest_path: resolved_path, ssh_enabled: true, launched,
        direct_remote: spec.direct_remote, cli_available,
    })
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn percent_encoding_follows_rfc3986_and_preserves_slashes() {
        assert_eq!(percent_encode_path("/home/dev/my repo"), "/home/dev/my%20repo");
        assert_eq!(percent_encode_path("/home/dev/a#b?c%20d"), "/home/dev/a%23b%3Fc%2520d");
        assert_eq!(percent_encode_path("/home/dev/ok-1.2_~"), "/home/dev/ok-1.2_~");
        let vscode = find_app("vscode").expect("vscode");
        assert_eq!(
            launch_args(vscode, "anclav-work", "/home/dev/my app").expect("args"),
            vec!["--folder-uri", "vscode-remote://ssh-remote+anclav-work/home/dev/my%20app"]
        );
        let zed = find_app("zed").expect("zed");
        assert_eq!(
            launch_args(zed, "anclav-work", "/home/dev/my app").expect("zed args"),
            vec!["zed://ssh/anclav-work/home/dev/my%20app"]
        );
    }

    #[test]
    fn guest_path_validation_normalizes_and_rejects_traversal_and_controls() {
        assert_eq!(resolve_guest_path(None, "dev").expect("default"), "/home/dev");
        assert_eq!(resolve_guest_path(Some(""), "root").expect("root"), "/root");
        assert_eq!(resolve_guest_path(Some("/home/dev/./proj/"), "dev").expect("norm"), "/home/dev/proj");
        assert_eq!(resolve_guest_path(Some("/"), "dev").expect("slash"), "/");
        for bad in ["relative/path", "/home/../etc", "/home/dev\0bad", "/home/dev\nbad"] {
            assert!(resolve_guest_path(Some(bad), "dev").is_err(), "expected err for {bad:?}");
        }
        assert!(resolve_guest_path(Some(&format!("/{}", "a".repeat(MAX_GUEST_PATH_BYTES))), "dev").is_err());
        let bundle = json!({ "profiles": [{ "id": "vps-1", "user": "root" }, { "id": "vps-2", "user": "ubuntu" }] });
        assert_eq!(extract_bundle_ssh_user(&bundle, "vps-1").as_deref(), Some("root"));
        assert_eq!(extract_bundle_ssh_user(&bundle, "vps-2").as_deref(), Some("ubuntu"));
        assert_eq!(resolve_guest_path(None, &extract_bundle_ssh_user(&bundle, "vps-1").expect("u")).expect("r"), "/root");
        assert!(path_is_inside_ci(Path::new(r"\\?\C:\Users\dev\AppData\Local\Microsoft\WinGet\Packages\pkg\opencode.exe"), Path::new(r"C:\Users\dev\AppData\Local\Microsoft\WinGet\Packages")));
        assert!(!path_is_inside_ci(Path::new(r"C:\Users\dev\AppData\Local\Microsoft\WinGet\PackagesEvil\opencode.exe"), Path::new(r"C:\Users\dev\AppData\Local\Microsoft\WinGet\Packages")));
    }

    #[test]
    fn discovery_and_schema_serialization_match_frontend_camel_case() {
        let dir = tempfile::tempdir().expect("tempdir");
        let roots = WinAppRoots {
            local_app_data: Some(dir.path().join("local")), program_files: Some(dir.path().join("pf")),
            program_files_x86: Some(dir.path().join("pf86")), user_profile: Some(dir.path().join("user")),
        };
        let code = dir.path().join("local").join("Programs").join("Microsoft VS Code").join("Code.exe");
        let claude = dir.path().join("local").join("AnthropicClaude").join("claude.exe");
        let opencode = dir.path().join("local").join("Programs").join("OpenCode").join("OpenCode.exe");
        for file in [&code, &claude, &opencode] {
            std::fs::create_dir_all(file.parent().expect("parent")).expect("mkdir");
            std::fs::write(file, b"").expect("write");
        }
        let views = list_in(&roots);
        let vsc = views.iter().find(|v| v.id == "vscode").expect("vscode");
        assert!(vsc.installed && vsc.direct_remote && !vsc.cli_available);
        assert!(views.iter().any(|v| v.id == "claude" && v.installed && !v.direct_remote));
        assert!(views.iter().any(|v| v.id == "opencode" && v.installed && v.cli_available));
        assert!(views.iter().any(|v| v.id == "zed" && !v.installed && v.direct_remote));

        let view_json = serde_json::to_value(vsc).expect("serialize view");
        assert_eq!(view_json["directRemote"], Value::Bool(true));
        assert_eq!(view_json["cliAvailable"], Value::Bool(false));
        assert!(view_json.get("iconDataUrl").is_none());

        let res = ConnectExternalResult {
            ssh_alias: "anclav-dev".into(), guest_path: "/home/dev".into(),
            ssh_enabled: true, launched: true, direct_remote: true, cli_available: false,
        };
        let res_json = serde_json::to_value(&res).expect("serialize result");
        assert_eq!(res_json["sshAlias"], "anclav-dev");
        assert_eq!(res_json["guestPath"], "/home/dev");
        assert_eq!(res_json["sshEnabled"], Value::Bool(true));
        assert!(validate_launch_exe(&code, roots.local_app_data.as_deref()).is_ok());
        assert!(validate_launch_exe(&dir.path().join("local").join("bad.cmd"), roots.local_app_data.as_deref()).is_err());
        let junction = dir.path().join("junc");
        let st = Command::new(crate::win_app::os_ops::system32_exe("cmd.exe"))
            .args(["/C", "mklink", "/J"]).arg(&junction).arg(code.parent().expect("p")).status().expect("mklink");
        assert!(st.success() && validate_launch_exe(&junction.join("Code.exe"), roots.local_app_data.as_deref()).is_err());
    }
}
