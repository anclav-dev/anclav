//! WireGuard `.conf` pickers and pending token store for Settings → Servers
//! (ADR 0019, Phase 3b). Private keys and raw `.conf` files stay in host memory
//! and the secret store — they never cross IPC to the `WebView`.

use std::collections::VecDeque;
use std::fmt;
use std::io::Read as _;
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use anclav_domain::{Exit, WireGuard, check_route};
use rand::Rng;
use serde::{Deserialize, Serialize};
use crate::AppHandle;
use zeroize::Zeroizing;

use crate::dialogs;
use crate::error::{Code, CommandError, CommandResult};
use crate::exits::{ExitInput, exit_from};
use crate::off_main;
use crate::servers::{ServerView, command_error, server_id, view_keyed};

/// Maximum number of unconsumed WireGuard configs held for «Add server».
const MAX_PENDING_WG: usize = 16;
/// How long a picked `.conf` stays valid before the person must pick it again.
const PENDING_WG_TTL: Duration = Duration::from_secs(30 * 60);
/// Maximum `.conf` file size accepted from disk (64 KiB).
const MAX_WG_CONF_BYTES: usize = 64 * 1024;
#[cfg(target_os = "macos")]
const OPEN_NONBLOCK: i32 = libc::O_NONBLOCK;
#[cfg(all(unix, not(target_os = "macos")))]
const OPEN_NONBLOCK: i32 = 0o4000;

/// Consumed pending WireGuard entry that may be put back if a subsequent
/// validation step fails, without refreshing its original TTL.
pub(crate) struct PendingRestore {
    token: String,
    wg: WireGuard,
    created_at: Instant,
}

impl fmt::Debug for PendingRestore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PendingRestore")
            .field("token", &"[token]")
            .field("wg", &self.wg)
            .finish_non_exhaustive()
    }
}

/// Parsed WireGuard `.conf` files picked for «Add server», keyed by an opaque
/// random token until `add_server` consumes them. Bounded in count and lifetime.
#[derive(Default)]
pub struct PendingServerWg {
    entries: Mutex<VecDeque<(String, WireGuard, Instant)>>,
}

impl fmt::Debug for PendingServerWg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let count = self.entries.lock().map_or(0, |q| q.len());
        f.debug_struct("PendingServerWg").field("count", &count).finish()
    }
}

impl PendingServerWg {
    fn prune(queue: &mut VecDeque<(String, WireGuard, Instant)>, now: Instant) {
        queue.retain(|(_, _, at)| now.saturating_duration_since(*at) <= PENDING_WG_TTL);
    }

    fn insert_at(&self, token: String, wg: WireGuard, created_at: Instant, now: Instant) {
        let mut queue = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        Self::prune(&mut queue, now);
        queue.retain(|(existing, _, _)| existing != &token);
        while queue.len() >= MAX_PENDING_WG {
            queue.pop_front();
        }
        queue.push_back((token, wg, created_at));
    }

    pub(crate) fn store(&self, wg: WireGuard) -> String {
        self.store_at(wg, Instant::now())
    }

    fn store_at(&self, wg: WireGuard, now: Instant) -> String {
        let mut rng = rand::rng();
        let token = format!("{:016x}{:016x}", rng.random::<u64>(), rng.random::<u64>());
        self.insert_at(token.clone(), wg, now, now);
        token
    }

    /// Re-inserts a consumed config if `add_server` failed validation so the
    /// person can fix a field without picking the `.conf` file again, while
    /// preserving its original `created_at` TTL.
    pub(crate) fn restore(&self, entry: PendingRestore) {
        self.restore_at(entry, Instant::now());
    }

    fn restore_at(&self, entry: PendingRestore, now: Instant) {
        if now.saturating_duration_since(entry.created_at) > PENDING_WG_TTL {
            return;
        }
        self.insert_at(entry.token, entry.wg, entry.created_at, now);
    }

    pub(crate) fn take(&self, token: &str) -> Option<(WireGuard, Instant)> {
        self.take_at(token, Instant::now())
    }

    pub(crate) fn take_restorable(&self, token: &str) -> Option<(WireGuard, PendingRestore)> {
        let (wg, created_at) = self.take(token)?;
        let restore = PendingRestore {
            token: token.to_owned(),
            wg: wg.clone(),
            created_at,
        };
        Some((wg, restore))
    }

    /// Drops and zeroizes every pending WireGuard configuration (e.g. on Panic Lock).
    pub(crate) fn clear_all(&self) {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    fn take_at(&self, token: &str, now: Instant) -> Option<(WireGuard, Instant)> {
        let mut queue = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        Self::prune(&mut queue, now);
        let pos = queue.iter().position(|(k, _, _)| k == token)?;
        queue.remove(pos).map(|(_, wg, created_at)| (wg, created_at))
    }
}

/// Public summary of a WireGuard `.conf` parsed on the host for «Add server».
/// Never carries the private or preshared key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PickedWireGuardView {
    pub token: String,
    pub endpoint: String,
    pub address: String,
}

/// A server route sent from the UI: `system`, `tor`, `http`, `socks5`,
/// `wireguard` referencing a host-side token returned by
/// [`pick_server_wireguard`], `saved` (a proxy of the library, `proxyId`) or
/// `server` (another kept server to go through, `serverId`).
#[derive(Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteInput {
    pub kind: String,
    #[serde(default)]
    pub endpoint: Option<String>,
    #[serde(default)]
    pub user: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub names: Option<String>,
    #[serde(default)]
    pub token: Option<String>,
    #[serde(default)]
    pub proxy_id: Option<String>,
    #[serde(default)]
    pub server_id: Option<String>,
}

impl fmt::Debug for RouteInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RouteInput")
            .field("kind", &self.kind)
            .field("endpoint", &self.endpoint)
            .field("user", &self.user)
            .field("password", &self.password.as_ref().map(|_| "[redacted]"))
            .field("names", &self.names)
            .field("token", &self.token.as_ref().map(|_| "[token]"))
            .field("proxy_id", &self.proxy_id)
            .field("server_id", &self.server_id)
            .finish()
    }
}

/// Converts a [`RouteInput`] into a domain [`Exit`], consuming any WireGuard
/// token from `pending`. Returns a [`PendingRestore`] so the caller can restore
/// it with its original TTL if a later validation step rejects the request.
pub(crate) fn resolve_route(
    input: &RouteInput,
    current: &Exit,
    pending: &PendingServerWg,
) -> CommandResult<(Exit, Option<PendingRestore>)> {
    if input.kind == "wireguard" {
        let token = input
            .token
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .ok_or_else(|| CommandError::new(Code::ServerValue).with("why", "wireguardMissing"))?;
        let (wg, created_at) = pending
            .take(token)
            .ok_or_else(|| CommandError::new(Code::ServerValue).with("why", "wireguardMissing"))?;
        let restore = Some(PendingRestore {
            token: token.to_owned(),
            wg: wg.clone(),
            created_at,
        });
        return Ok((Exit::WireGuard(Box::new(wg)), restore));
    }
    let mut exit_input = ExitInput::default();
    exit_input.kind.clone_from(&input.kind);
    exit_input.endpoint.clone_from(&input.endpoint);
    exit_input.user.clone_from(&input.user);
    exit_input.password.clone_from(&input.password);
    exit_input.names.clone_from(&input.names);
    Ok((exit_from(&exit_input, current)?, None))
}

/// Opens a regular `.conf` file non-blockingly, reads up to `MAX_WG_CONF_BYTES`
/// into zeroized buffers, and parses it strictly as a [`WireGuard`] config.
pub(crate) fn read_wireguard_conf_file(path: &Path) -> CommandResult<WireGuard> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    options.custom_flags(OPEN_NONBLOCK);
    let file = options.open(path)?;
    if !file.metadata()?.file_type().is_file() {
        return Err(
            CommandError::new(Code::WireGuard).with("problem", "configuration path must be a regular file")
        );
    }
    let mut bytes = Zeroizing::new(Vec::new());
    file.take(MAX_WG_CONF_BYTES as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > MAX_WG_CONF_BYTES {
        return Err(CommandError::new(Code::WireGuard).with("problem", "configuration file is too large"));
    }
    let raw = std::mem::take(&mut *bytes);
    let text = match String::from_utf8(raw) {
        Ok(s) => Zeroizing::new(s),
        Err(e) => {
            let _ = Zeroizing::new(e.into_bytes());
            return Err(CommandError::new(Code::WireGuard).with("problem", "configuration file is not UTF-8"));
        }
    };
    Ok(WireGuard::from_conf(&text)?)
}

/// Opens a regular `.conf` file via [`read_wireguard_conf_file`] and verifies
/// it is acceptable as a server route.
pub(crate) fn read_wireguard_conf(path: &Path) -> CommandResult<WireGuard> {
    let wg = read_wireguard_conf_file(path)?;
    let public = Exit::WireGuard(Box::new(wg.clone())).public();
    check_route(&public).map_err(|e| command_error(&anclav_app::AppError::Server(e)))?;
    Ok(wg)
}

/// Opens a native `.conf` picker for «Add server», parses and holds the config
/// on the host under a random token, and returns only its public endpoint and
/// tunnel address. Returns `None` when the person cancels the dialog.
#[tauri::command]
pub async fn pick_server_wireguard(app: AppHandle) -> CommandResult<Option<PickedWireGuardView>> {
    let Some(path) = dialogs::pick_file(&app, "WireGuard configuration", &["conf"]).await else {
        return Ok(None);
    };
    off_main::run(app, move |_, shared| {
        let wg = read_wireguard_conf(&path)?;
        let endpoint = wg.endpoint.to_string();
        let address = format!("{}/{}", wg.address.addr, wg.address.prefix);
        let token = shared.pending_server_wg.store(wg);
        Ok(Some(PickedWireGuardView {
            token,
            endpoint,
            address,
        }))
    })
    .await
}

/// Opens a native `.conf` picker and applies the WireGuard tunnel as an existing
/// server's route. Returns `None` when the person cancels the dialog.
#[tauri::command]
pub async fn choose_server_wireguard(app: AppHandle, id: String) -> CommandResult<Option<ServerView>> {
    let Some(path) = dialogs::pick_file(&app, "WireGuard configuration", &["conf"]).await else {
        return Ok(None);
    };
    off_main::run(app, move |_, shared| {
        let wg = read_wireguard_conf(&path)?;
        shared.core.prepare_secrets();
        let sid = server_id(&id)?;
        let server = shared
            .core
            .servers()
            .set_route(&sid, &Exit::WireGuard(Box::new(wg)))?;
        shared.core.relink_server(&sid);
        Ok(Some(view_keyed(&shared.core, &server)))
    })
    .await
}

#[cfg(test)]
#[path = "servers_wg_tests.rs"]
mod tests;
