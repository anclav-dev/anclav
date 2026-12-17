//! Guest image, disk, network, secret store, browser extension, and SSH config checks.

use std::path::Path;

use anclav_domain::{EntryRoute, IMAGE_BROWSER_LAYER, IMAGE_FILES};

use super::host::{self, dir_size_bytes, format_bytes, volume_space};
use super::redact::sanitize;
use super::{CheckStatus, DoctorCheck, LOW_DISK_WARN_BYTES, SecretStoreProbe};
use crate::images::FsImages;
use crate::layout::Layout;
use crate::local_vault::VAULT_FILE;
use crate::native_host;
use crate::settings::Settings;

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

pub(super) fn check_guest_image(layout: &Layout, expected_protocol: Option<u32>) -> DoctorCheck {
    const ID: &str = "guest_image";
    const LABEL: &str = "Guest image";
    let info = match FsImages::new(layout.clone()).current_info() {
        Ok(Some(info)) => info,
        Ok(None) => {
            return mk(
                ID,
                LABEL,
                CheckStatus::Fail,
                "no guest image installed".into(),
                Some("run `anclav image-update` or import a built image".into()),
            );
        }
        Err(err) => {
            return mk(
                ID,
                LABEL,
                CheckStatus::Fail,
                format!(
                    "could not read current guest image: {}",
                    sanitize(&err.to_string())
                ),
                None,
            );
        }
    };
    let dir = layout.images().join(&info.id);
    let missing: Vec<&str> = IMAGE_FILES
        .into_iter()
        .filter(|f| !dir.join(f).is_file())
        .collect();
    if !missing.is_empty() {
        return mk(
            ID,
            LABEL,
            CheckStatus::Fail,
            format!("{} is missing required files: {}", info.id, missing.join(", ")),
            None,
        );
    }
    let browser_note = if dir.join(IMAGE_BROWSER_LAYER).is_file() {
        "browser layer present"
    } else {
        "no browser layer"
    };
    if let Some(expected) = expected_protocol
        && !info.fits(expected)
    {
        return mk(
            ID,
            LABEL,
            CheckStatus::Warn,
            format!(
                "{} (kernel {}) protocol {:?} != expected {expected}; {browser_note}",
                info.id, info.manifest.kernel_release, info.manifest.guest_protocol
            ),
            Some("run `anclav image-update` to match this version".into()),
        );
    }
    mk(
        ID,
        LABEL,
        CheckStatus::Ok,
        format!(
            "{} (kernel {}, {browser_note})",
            info.id, info.manifest.kernel_release
        ),
        None,
    )
}

pub(super) fn check_disk_space(layout: &Layout) -> DoctorCheck {
    const ID: &str = "disk_space";
    const LABEL: &str = "Cache & disk space";
    let cache_bytes = dir_size_bytes(&layout.cache());
    let Some((_, free_bytes)) = volume_space(layout.home()) else {
        return mk(
            ID,
            LABEL,
            CheckStatus::Warn,
            format!("cache {}, free disk space unavailable", format_bytes(cache_bytes)),
            None,
        );
    };
    let low = free_bytes < LOW_DISK_WARN_BYTES;
    mk(
        ID,
        LABEL,
        if low { CheckStatus::Warn } else { CheckStatus::Ok },
        format!(
            "{} free on data volume, cache {}",
            format_bytes(free_bytes),
            format_bytes(cache_bytes)
        ),
        low.then(|| {
            format!(
                "less than {} free on data volume",
                format_bytes(LOW_DISK_WARN_BYTES)
            )
        }),
    )
}

/// Why the host network was not probed, as the check says it: `anclav doctor
/// --offline` (and the app's doctor) skip it; a bug report never probes.
pub(super) const SKIPPED_OFFLINE: &str = "skipped (offline)";
pub(super) const NOT_IN_BUG_REPORTS: &str = "not checked in bug reports";

/// `not_probed`: why reachability is not checked this time (`None`: probe it).
pub(super) fn check_network(settings: Option<&Settings>, not_probed: Option<&str>) -> DoctorCheck {
    const ID: &str = "network";
    const LABEL: &str = "Host network / proxy";
    let Some(settings) = settings else {
        return mk(
            ID,
            LABEL,
            CheckStatus::Fail,
            "settings.json cannot be read: no machine starts and no route is checked until it is fixed"
                .to_owned(),
            Some(
                "removing it instead turns the global entry hop and every other setting back to the defaults"
                    .to_owned(),
            ),
        );
    };
    let proxy = host::detect_host_proxy();
    let proxy_label = proxy
        .as_ref()
        .map_or_else(|| "no host proxy".to_owned(), |(_, shown)| shown.clone());
    let entry_note = match &settings.default_entry {
        EntryRoute::Off => None,
        EntryRoute::Proxy { .. } => Some("default entry: proxy"),
        EntryRoute::Tor { .. } => Some("default entry: tor"),
        EntryRoute::WireGuard(_) => Some("default entry: wireguard"),
        EntryRoute::SshServer { .. } => Some("default entry: ssh server"),
    };
    let prefix = match entry_note {
        Some(e) => format!("{proxy_label}, {e}"),
        None => proxy_label,
    };
    if let Some(why) = not_probed {
        return mk(
            ID,
            LABEL,
            CheckStatus::Ok,
            format!("{prefix}; reachability {why}"),
            None,
        );
    }
    match host::probe_connectivity(proxy.as_ref().map(|(raw, _)| raw.as_str())) {
        Ok(msg) => mk(ID, LABEL, CheckStatus::Ok, format!("{prefix}; {msg}"), None),
        Err(msg) => mk(
            ID,
            LABEL,
            CheckStatus::Warn,
            format!("{prefix}; {}", sanitize(&msg)),
            None,
        ),
    }
}

pub(super) fn check_secret_store(layout: &Layout, probe: &SecretStoreProbe) -> DoctorCheck {
    const ID: &str = "secret_store";
    const LABEL: &str = "Secret store";
    let file_note = if layout.home().join(VAULT_FILE).is_file() {
        ", vault.enc present"
    } else {
        ""
    };
    if !probe.accessible {
        return mk(
            ID,
            LABEL,
            CheckStatus::Fail,
            format!("{} unavailable{file_note}", probe.backend),
            probe.detail.as_deref().map(sanitize),
        );
    }
    let (status, orphan_note) = match (probe.orphan_count, probe.removed_orphans) {
        (Some(0) | None, _) => (CheckStatus::Ok, "0 orphan items".to_owned()),
        (Some(n), true) => (CheckStatus::Ok, format!("removed {n} orphan item(s)")),
        (Some(n), false) => (
            CheckStatus::Warn,
            format!("{n} orphan item(s); run `anclav doctor --yes` to remove"),
        ),
    };
    mk(
        ID,
        LABEL,
        status,
        format!("{} accessible{file_note}; {orphan_note}", probe.backend),
        probe.detail.as_deref().map(sanitize),
    )
}

pub(super) fn check_browser_extension(layout: &Layout, user_home: Option<&Path>) -> DoctorCheck {
    const ID: &str = "browser_extension";
    const LABEL: &str = "Browser extension";
    let Some(home) = user_home
        .map(Path::to_path_buf)
        .or_else(|| Layout::user_home().ok())
    else {
        return mk(
            ID,
            LABEL,
            CheckStatus::Warn,
            "could not determine home directory".into(),
            None,
        );
    };
    let statuses = native_host::status_in(&home, layout.home());
    let valid: Vec<&str> = statuses
        .iter()
        .filter(|s| s.installed && s.valid_wrapper)
        .map(|s| s.label)
        .collect();
    let broken: Vec<&str> = statuses
        .iter()
        .filter(|s| s.installed && !s.valid_wrapper)
        .map(|s| s.label)
        .collect();
    if !broken.is_empty() {
        return mk(
            ID,
            LABEL,
            CheckStatus::Warn,
            format!("stale or invalid native-host manifest for {}", broken.join(", ")),
            (!valid.is_empty()).then(|| format!("valid: {}", valid.join(", "))),
        );
    }
    let summary = if valid.is_empty() {
        "native-host manifest not installed (optional)".into()
    } else {
        format!("native-host installed for {}", valid.join(", "))
    };
    mk(ID, LABEL, CheckStatus::Ok, summary, None)
}

pub(super) fn check_ssh_config(
    layout: &Layout,
    enabled: bool,
    include_installed: Option<bool>,
) -> DoctorCheck {
    const ID: &str = "ssh_config";
    const LABEL: &str = "SSH config integration";
    let entries_exists = layout.ssh_entries().is_file();
    if !enabled {
        return mk(ID, LABEL, CheckStatus::Ok, "disabled in settings".into(), None);
    }
    match (include_installed, entries_exists) {
        (Some(true), true) => mk(
            ID,
            LABEL,
            CheckStatus::Ok,
            "enabled; ~/.ssh/config Include line and ssh_config file valid".into(),
            None,
        ),
        (Some(false), _) => mk(
            ID,
            LABEL,
            CheckStatus::Warn,
            "enabled in settings, but Include line is missing from ~/.ssh/config".into(),
            Some(if entries_exists {
                "ssh_config file exists".into()
            } else {
                "ssh_config file is also missing".into()
            }),
        ),
        (_, false) => mk(
            ID,
            LABEL,
            CheckStatus::Warn,
            "enabled in settings, but data dir ssh_config file is missing".into(),
            None,
        ),
        (None, true) => mk(
            ID,
            LABEL,
            CheckStatus::Warn,
            "enabled; ssh_config exists but ~/.ssh/config could not be inspected".into(),
            None,
        ),
    }
}
