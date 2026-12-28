//! Pure, allowlisted collection helpers for `TelemetryPayload` (zero PII, zero
//! paths, zero network addresses).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anclav_app::effective_entry_route;
use anclav_domain::{EntryRoute, Profile, ProxyKind, PublicExit, SavedProxy};
use anclav_store_fs::{
    Settings, normalize_connected_editor, normalize_first_run_error, normalize_onboarding_milestone,
};

use crate::error::{Code, CommandError, ErrorKind};

const MACOS_CASKROOMS: [&str; 2] = ["/opt/homebrew/Caskroom/anclav", "/usr/local/Caskroom/anclav"];
const LINUX_DPKG_LIST: &str = "/var/lib/dpkg/info/anclav.list";

/// Sorted unique exit protocol names across all profiles, plus `"chain"` when
/// a non-`None` exit uses a non-`Off` effective entry hop.
pub(super) fn collect_exit_modes(
    settings: &Settings,
    profiles: &[Profile],
    proxies: &[SavedProxy],
) -> Vec<&'static str> {
    let mut modes = BTreeSet::new();
    for p in profiles {
        let mode = match &p.exit {
            PublicExit::WireGuard(_) => "wireguard",
            PublicExit::Socks5(_) => "socks5",
            PublicExit::Http(_) => "http",
            PublicExit::Ssh(_) => "ssh",
            PublicExit::Tor(_) => "tor",
            PublicExit::System => "system",
            PublicExit::None => "none",
            PublicExit::Saved { id } => {
                proxies
                    .iter()
                    .find(|sp| &sp.id == id)
                    .map_or("socks5", |sp| match sp.kind {
                        ProxyKind::Http => "http",
                        ProxyKind::Socks5 => "socks5",
                    })
            }
        };
        modes.insert(mode);
        if !matches!(p.exit, PublicExit::None) && !effective_entry_route(p, &settings.default_entry).is_off()
        {
            modes.insert("chain");
        }
    }
    modes.into_iter().collect()
}

/// Reports `"windows"` when running as the WSL2 headless daemon on Windows,
/// otherwise the compile-time target OS (`std::env::consts::OS`).
pub(crate) fn telemetry_os() -> &'static str {
    if cfg!(feature = "headless-daemon") || anclav_store_fs::wsl_engine_detected() {
        "windows"
    } else {
        std::env::consts::OS
    }
}

/// Detects the current host's installation channel from fixed OS markers
/// without ever returning or storing filesystem paths.
pub(super) fn detect_install_channel() -> &'static str {
    let appimage = std::env::var("APPIMAGE").ok();
    let exe = std::env::current_exe().ok();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    detect_install_channel_with(
        telemetry_os(),
        appimage.as_deref(),
        exe.as_deref(),
        home.as_deref(),
        Path::exists,
    )
}

/// Pure testable installation channel classifier returning strictly one of the
/// allowlisted channel strings (never emits any filesystem path).
pub(super) fn detect_install_channel_with(
    os: &str,
    appimage_env: Option<&str>,
    exe_path: Option<&Path>,
    home_dir: Option<&Path>,
    path_exists: impl Fn(&Path) -> bool,
) -> &'static str {
    let exe_str = exe_path.map(Path::to_string_lossy);
    match os {
        "windows" => "exe",
        "macos" => {
            let is_cask = MACOS_CASKROOMS.iter().any(|p| path_exists(Path::new(p)))
                || exe_str.as_deref().is_some_and(|s| s.contains("Caskroom"));
            if is_cask {
                "brew"
            } else if exe_str
                .as_deref()
                .is_some_and(|s| s.contains(".app/Contents/MacOS/"))
            {
                "dmg"
            } else {
                "unknown"
            }
        }
        "linux" => {
            if appimage_env.is_some_and(|v| !v.trim().is_empty()) {
                return "appimage";
            }
            if path_exists(Path::new(LINUX_DPKG_LIST))
                || exe_path.is_some_and(|p| p.starts_with("/usr/bin") || p.starts_with("/usr/lib/anclav"))
            {
                return "deb";
            }
            if exe_str
                .as_deref()
                .is_some_and(|s| s.contains("linuxbrew") || s.contains("Cellar"))
            {
                return "brew";
            }
            let is_script = home_dir.is_some_and(|home| {
                let local_bin = home.join(".local/bin");
                let local_lib = home.join(".local/lib/anclav");
                let local_share = home.join(".local/share/anclav");
                path_exists(&local_share.join(".install-script"))
                    || exe_path.is_some_and(|p| {
                        p.starts_with(&local_bin) || p.starts_with(&local_lib) || p.starts_with(&local_share)
                    })
            }) || exe_str.as_deref().is_some_and(|s| {
                s.contains("/.local/bin/")
                    || s.contains("/.local/lib/anclav/")
                    || s.contains("/.local/share/anclav/")
            });
            if is_script { "script" } else { "unknown" }
        }
        _ => "unknown",
    }
}

fn is_loopback_proxy_host(raw: &str) -> bool {
    let host = raw.trim().trim_matches(['[', ']']);
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

fn entry_uses_loopback_proxy(route: &EntryRoute) -> bool {
    matches!(route, EntryRoute::Proxy { proxy, .. } if is_loopback_proxy_host(&proxy.host))
}

fn uses_local_vpn_bridge(settings: &Settings, profiles: &[Profile], proxies: &[SavedProxy]) -> bool {
    let profile_loopback = profiles.iter().any(|p| {
        matches!(&p.exit, PublicExit::Socks5(px) | PublicExit::Http(px) if is_loopback_proxy_host(&px.host))
            || entry_uses_loopback_proxy(&effective_entry_route(p, &settings.default_entry))
    });
    profile_loopback
        || entry_uses_loopback_proxy(&settings.default_entry)
        || proxies.iter().any(|sp| is_loopback_proxy_host(&sp.proxy.host))
}

/// Sorted unique enabled feature flags from the strict 5-flag allowlist.
pub(super) fn collect_feature_flags(
    settings: &Settings,
    profiles: &[Profile],
    proxies: &[SavedProxy],
) -> Vec<&'static str> {
    let mut flags = BTreeSet::new();
    if settings.telemetry.host_tools_mcp_used || profiles.iter().any(|p| p.host_build_mode.is_enabled()) {
        flags.insert("host_tools_mcp");
    }
    if settings.mcp_enabled {
        flags.insert("anclav_mcp");
    }
    if profiles.iter().any(|p| !p.projects.is_empty()) {
        flags.insert("has_synced_project");
    }
    if profiles.iter().any(|p| p.encrypted) {
        flags.insert("encrypted_profile");
    }
    if uses_local_vpn_bridge(settings, profiles, proxies) {
        flags.insert("local_vpn_bridge");
    }
    flags.into_iter().collect()
}

/// Sorted unique connected editors, re-normalized through the strict allowlist.
pub(super) fn collect_connected_editors(settings: &Settings) -> Vec<&'static str> {
    settings
        .telemetry
        .connected_editors
        .iter()
        .map(String::as_str)
        .map(normalize_connected_editor)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// Sorted unique onboarding milestones combining persisted entries and live derivations.
pub(super) fn collect_onboarding_milestones(
    settings: &Settings,
    profiles: &[Profile],
    has_image: bool,
) -> Vec<&'static str> {
    let mut milestones: BTreeSet<&'static str> = settings
        .telemetry
        .onboarding_milestones
        .iter()
        .map(String::as_str)
        .filter_map(normalize_onboarding_milestone)
        .collect();
    if has_image {
        milestones.insert("image_ready");
    }
    if !profiles.is_empty() {
        milestones.insert("profile_created");
    }
    if profiles.iter().any(|p| !p.harnesses.is_empty()) {
        milestones.insert("first_browser_or_agent");
    }
    milestones.into_iter().collect()
}

/// Normalized first-run error class, suppressed once `vm_booted_ok` is reached.
pub(super) fn resolve_first_run_error(
    settings: &Settings,
    milestones: &[&'static str],
) -> Option<&'static str> {
    if milestones.contains(&"vm_booted_ok") {
        return None;
    }
    settings
        .telemetry
        .first_run_error
        .as_deref()
        .map(normalize_first_run_error)
}

/// Maps a VM start/boot `CommandError` into a coarse allowlisted error class
/// without storing any raw error text.
pub(crate) fn classify_boot_error(err: &CommandError) -> &'static str {
    match err.code {
        Code::NoImage | Code::ImageOutdated | Code::ImageRelease => "image_download_failed",
        Code::NoExit
        | Code::ExitDown
        | Code::ExitPin
        | Code::NetworkStopped
        | Code::EntryIncompatible
        | Code::ProxyNotFound
        | Code::ProxyAddress
        | Code::ProxyHost
        | Code::ProxyPort
        | Code::ProxyLogin
        | Code::ProxyPassword
        | Code::WireGuard
        | Code::TorBridge
        | Code::SshExit => "exit_failed",
        Code::MachineLate | Code::AgentSilent | Code::BootStopped => "vm_boot_timeout",
        Code::MachineSetup | Code::MachineFailed | Code::Failed | Code::ServerUnusable => {
            if let Some(detail) = err.params.get("detail") {
                let lower = detail.to_ascii_lowercase();
                if lower.contains("/dev/kvm") || lower.contains("kvm") || lower.contains("hv_error") {
                    return "kvm_unavailable";
                }
                if lower.contains("timed out") || lower.contains("timeout") {
                    return "vm_boot_timeout";
                }
            }
            "other"
        }
        _ => match err.kind {
            ErrorKind::NoImage => "image_download_failed",
            ErrorKind::Offline => "exit_failed",
            _ => "other",
        },
    }
}
