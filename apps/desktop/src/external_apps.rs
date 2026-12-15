//! One-click connection from a profile to allowlisted external editors and AI
//! coding managers on this computer.
//!
//! Security boundary: the frontend passes only an allowlisted `app_id`, a
//! profile ID, and an optional guest path. Bundle paths and URI schemes are
//! fixed compile-time constants; launches invoke `/usr/bin/open` or allowlisted
//! bundle CLIs directly with explicit argument arrays and zero shell
//! interpolation.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::AppHandle;

#[path = "external_apps_cli.rs"]
mod cli;

use crate::Shared;
use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;

const SYSTEM_APPLICATIONS: &str = "/Applications";
const USER_APPLICATIONS: &str = "Applications";
const MAX_GUEST_PATH_BYTES: usize = 4096;

/// Category of an allowlisted external app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ExternalAppKind {
    Manager,
    Editor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RemoteUriScheme {
    VsCode(&'static str),
    Zed,
}

#[derive(Debug, Clone, Copy)]
struct ExternalAppSpec {
    id: &'static str,
    title: &'static str,
    kind: ExternalAppKind,
    direct_remote: bool,
    bundles: &'static [&'static str],
    scheme: Option<RemoteUriScheme>,
}

impl ExternalAppSpec {
    const fn manager(id: &'static str, title: &'static str, bundles: &'static [&'static str]) -> Self {
        Self {
            id,
            title,
            kind: ExternalAppKind::Manager,
            direct_remote: false,
            bundles,
            scheme: None,
        }
    }

    const fn editor(
        id: &'static str,
        title: &'static str,
        bundles: &'static [&'static str],
        scheme: RemoteUriScheme,
    ) -> Self {
        Self {
            id,
            title,
            kind: ExternalAppKind::Editor,
            direct_remote: true,
            bundles,
            scheme: Some(scheme),
        }
    }
}

const CATALOG: &[ExternalAppSpec] = &[
    // AI coding managers (SSH handoff)
    ExternalAppSpec::manager("t3code", "T3 Code", &["T3 Code.app", "T3 Code (Beta).app"]),
    ExternalAppSpec::manager("orca", "Orca", &["Orca.app"]),
    ExternalAppSpec::manager("herdr", "herdr", &["Herdr.app", "herdr.app"]),
    ExternalAppSpec::manager("opencode", "OpenCode", &["OpenCode.app"]),
    ExternalAppSpec::manager("claude", "Claude Desktop", &["Claude.app"]),
    ExternalAppSpec::manager("codex", "Codex", &["Codex.app"]),
    ExternalAppSpec::manager("cmux", "cmux", &["cmux.app", "Cmux.app"]),
    ExternalAppSpec::manager("superset", "Superset", &["Superset.app", "Paradev.app"]),
    // Direct 1-click Remote SSH AI IDEs & editors
    ExternalAppSpec::editor(
        "antigravity",
        "Antigravity",
        &["Antigravity.app"],
        RemoteUriScheme::VsCode("antigravity"),
    ),
    ExternalAppSpec::editor(
        "cursor",
        "Cursor",
        &["Cursor.app"],
        RemoteUriScheme::VsCode("cursor"),
    ),
    ExternalAppSpec::editor(
        "windsurf",
        "Windsurf",
        &["Windsurf.app"],
        RemoteUriScheme::VsCode("windsurf"),
    ),
    ExternalAppSpec::editor("kiro", "Kiro", &["Kiro.app"], RemoteUriScheme::VsCode("kiro")),
    ExternalAppSpec::editor(
        "vscode",
        "VS Code",
        &["Visual Studio Code.app"],
        RemoteUriScheme::VsCode("vscode"),
    ),
    ExternalAppSpec::editor(
        "vscodium",
        "VSCodium",
        &["VSCodium.app"],
        RemoteUriScheme::VsCode("vscodium"),
    ),
    ExternalAppSpec::editor("zed", "Zed", &["Zed.app"], RemoteUriScheme::Zed),
];

/// An allowlisted external app as the UI displays it.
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

fn application_roots() -> Vec<PathBuf> {
    let mut roots = vec![PathBuf::from(SYSTEM_APPLICATIONS)];
    if let Some(home) = std::env::var_os("HOME") {
        roots.push(PathBuf::from(home).join(USER_APPLICATIONS));
    }
    roots
}

fn find_bundle_in(roots: &[PathBuf], bundles: &[&str]) -> Option<PathBuf> {
    for bundle in bundles {
        for root in roots {
            let candidate = root.join(bundle);
            if candidate.is_dir() {
                return Some(candidate);
            }
        }
    }
    None
}

fn find_app(app_id: &str) -> Result<&'static ExternalAppSpec, CommandError> {
    CATALOG
        .iter()
        .find(|spec| spec.id == app_id)
        .ok_or_else(|| CommandError::new(Code::ExternalApp).with("why", "unknown"))
}

fn validate_ssh_alias(alias: &str) -> Result<(), CommandError> {
    let valid = !alias.is_empty()
        && !alias.starts_with('-')
        && alias
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if !valid {
        return Err(CommandError::internal("invalid ssh alias"));
    }
    Ok(())
}

/// Validates and normalizes an absolute POSIX path inside the guest, or falls
/// back to `/home/<default_user>` when omitted/empty.
fn resolve_guest_path(guest_path: Option<&str>, default_user: &str) -> Result<String, CommandError> {
    let raw = match guest_path {
        Some(path) if !path.is_empty() => path,
        _ if default_user == "root" => return Ok("/root".to_owned()),
        _ => return Ok(format!("/home/{default_user}")),
    };
    if raw.len() > MAX_GUEST_PATH_BYTES || !raw.starts_with('/') || raw.chars().any(char::is_control) {
        return Err(CommandError::new(Code::ExternalApp).with("why", "invalidPath"));
    }
    let mut segments = Vec::new();
    for segment in raw.split('/') {
        if segment == ".." {
            return Err(CommandError::new(Code::ExternalApp).with("why", "invalidPath"));
        }
        if !segment.is_empty() && segment != "." {
            segments.push(segment);
        }
    }
    if segments.is_empty() {
        Ok("/".to_owned())
    } else {
        Ok(format!("/{}", segments.join("/")))
    }
}

/// Percent-encodes every path segment per RFC 3986 while preserving `/`.
fn percent_encode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for byte in path.bytes() {
        if byte == b'/' || byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

fn build_remote_uri(
    spec: &ExternalAppSpec,
    ssh_alias: &str,
    guest_path: &str,
) -> Result<String, CommandError> {
    validate_ssh_alias(ssh_alias)?;
    let encoded_path = percent_encode_path(guest_path);
    match spec.scheme {
        Some(RemoteUriScheme::VsCode(scheme)) => Ok(format!(
            "{scheme}://vscode-remote/ssh-remote+{ssh_alias}{encoded_path}"
        )),
        Some(RemoteUriScheme::Zed) => Ok(format!("zed://ssh/{ssh_alias}{encoded_path}")),
        None => Err(CommandError::internal("app has no remote URI scheme")),
    }
}

fn find_installed_target(spec: &ExternalAppSpec, roots: &cli::CliSearchRoots) -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        find_bundle_in(&roots.app_roots, spec.bundles)
    }
    #[cfg(not(target_os = "macos"))]
    {
        find_bundle_in(&roots.app_roots, spec.bundles).or_else(|| cli::find_linux_app_bin(spec.id, roots))
    }
}

fn is_vscode_ide_bundle(bundle: &Path) -> bool {
    bundle.join("Contents/Resources/app/product.json").is_file()
        || bundle.join("Contents/Resources/app/bin/antigravity").is_file()
}

fn effective_kind_and_remote(spec: &ExternalAppSpec, target: Option<&Path>) -> (ExternalAppKind, bool) {
    if spec.id == "antigravity" {
        let is_ide = target.is_some_and(|path| {
            if path.is_dir() {
                is_vscode_ide_bundle(path)
            } else {
                cfg!(not(target_os = "macos"))
            }
        });
        return if is_ide {
            (ExternalAppKind::Editor, true)
        } else {
            (ExternalAppKind::Manager, false)
        };
    }
    (spec.kind, spec.direct_remote)
}

fn list_in(roots: &cli::CliSearchRoots) -> Vec<ExternalAppView> {
    CATALOG
        .iter()
        .map(|spec| {
            let bundle = find_installed_target(spec, roots);
            let cli_available = cli::find_cli(spec.id, roots).is_some();
            let (kind, direct_remote) = effective_kind_and_remote(spec, bundle.as_deref());
            let icon_data_url = bundle
                .as_deref()
                .and_then(crate::external_app_icons::bundle_icon_data_url);
            ExternalAppView {
                id: spec.id,
                title: spec.title,
                kind,
                installed: bundle.is_some() || cli_available,
                direct_remote,
                cli_available,
                icon_data_url,
            }
        })
        .collect()
}

/// Lists all allowlisted external apps and whether each is installed locally.
#[tauri::command]
pub async fn list_external_apps(app: AppHandle) -> CommandResult<Vec<ExternalAppView>> {
    off_main::run(app, |_, _| {
        Ok(list_in(&cli::CliSearchRoots::host(application_roots())))
    })
    .await
}

fn connect(
    shared: &Shared,
    profile_id: &str,
    app_id: &str,
    guest_path: Option<&str>,
) -> CommandResult<ConnectExternalResult> {
    let profile = shared.core.profile(profile_id)?;
    let spec = find_app(app_id)?;
    let ssh_alias = anclav_ssh::ssh_alias(&profile.id);
    validate_ssh_alias(&ssh_alias)?;
    let active_user = shared.core.machines().status(&profile.id).ok().map_or_else(
        || profile.device.user.as_str().to_owned(),
        |status| status.identity(&profile).user.as_str().to_owned(),
    );
    let resolved_guest_path = resolve_guest_path(guest_path, &active_user)?;

    let roots = cli::CliSearchRoots::host(application_roots());
    let bundle = find_installed_target(spec, &roots);
    let cli_bin = cli::find_cli(spec.id, &roots);
    let cli_available = cli_bin.is_some();
    let (_, direct_remote) = effective_kind_and_remote(spec, bundle.as_deref());
    if direct_remote && bundle.is_none() {
        return Err(CommandError::new(Code::ExternalApp)
            .with("why", "notInstalled")
            .with("name", spec.title));
    }

    crate::agent_ssh::ensure_enabled(&shared.core)?;

    let launched = if direct_remote {
        let Some(bundle_path) = bundle else {
            return Err(CommandError::new(Code::ExternalApp)
                .with("why", "notInstalled")
                .with("name", spec.title));
        };
        let uri = build_remote_uri(spec, &ssh_alias, &resolved_guest_path)?;
        cli::open_uri(spec.id, &bundle_path, &uri, spec.title)?;
        true
    } else if let Some(cli_path) = cli_bin {
        cli::launch_cli(spec.id, &cli_path, &ssh_alias, spec.title)?;
        if spec.id == "herdr"
            && let Some(bundle_path) = bundle
        {
            cli::open_bundle(&bundle_path, spec.title)?;
        }
        true
    } else if let Some(bundle_path) = bundle {
        cli::open_bundle(&bundle_path, spec.title)?;
        true
    } else {
        false
    };

    Ok(ConnectExternalResult {
        ssh_alias,
        guest_path: resolved_guest_path,
        ssh_enabled: true,
        launched,
        direct_remote,
        cli_available,
    })
}

/// Auto-enables SSH hosts if needed and connects the profile to an allowlisted
/// external editor or AI coding manager.
#[tauri::command]
pub async fn connect_external_app(
    app: AppHandle,
    profile_id: String,
    app_id: String,
    guest_path: Option<String>,
) -> CommandResult<ConnectExternalResult> {
    off_main::run(app, move |_, shared| {
        connect(shared, &profile_id, &app_id, guest_path.as_deref())
    })
    .await
}

#[cfg(test)]
#[path = "external_apps_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "external_apps_cli_tests.rs"]
mod cli_tests;
