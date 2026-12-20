//! Ephemeral runtime state (`<run_dir>/agent-browser.json`) and persistent
//! RFB session pool for AI agent control of a profile's existing Camoufox
//! browser (ADR 0031).

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use anclav_domain::ProfileId;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::rfb::{CapturedScreenshot, MouseButton, RfbSession};
use crate::rfb_image::{CoordinateSpace, ImageFormat, ScreenshotMeta};

/// Ephemeral runtime state file inside `<run_dir>/`.
pub const AGENT_BROWSER_FILE: &str = "agent-browser.json";
/// Advisory lock file serializing read-modify-write on `agent-browser.json`.
const AGENT_BROWSER_LOCK: &str = "agent-browser.lock";
/// How long after the last MCP/CLI browser action the UI shows "Agent active".
pub const AGENT_ACTIVE_WINDOW_MS: u64 = 15_000;

static WRITE_SEQ: AtomicU64 = AtomicU64::new(0);

/// On-disk runtime state for one profile's AI agent browser control.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentBrowserState {
    #[serde(default)]
    pub paused: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_action_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_action: Option<String>,
}

/// Snapshot returned to Desktop UI, MCP `status`, and CLI `status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentBrowserStatus {
    pub enabled: bool,
    pub active: bool,
    pub paused: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_action_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_action: Option<String>,
}

impl AgentBrowserState {
    pub fn into_status(self, enabled: bool) -> AgentBrowserStatus {
        let now = now_ms();
        let active = enabled
            && !self.paused
            && self
                .last_action_at_ms
                .is_some_and(|ts| now.saturating_sub(ts) <= AGENT_ACTIVE_WINDOW_MS);
        AgentBrowserStatus {
            enabled,
            active,
            paused: self.paused,
            last_action_at_ms: self.last_action_at_ms,
            last_action: self.last_action,
        }
    }
}

/// Derives the runtime state path beside `view.sock` inside `<run_dir>/`.
pub fn state_path_for_view(view_socket: &Path) -> PathBuf {
    view_socket.parent().map_or_else(
        || PathBuf::from(AGENT_BROWSER_FILE),
        |dir| dir.join(AGENT_BROWSER_FILE),
    )
}

/// Reads `<run_dir>/agent-browser.json`, returning default state if missing or invalid.
pub fn read_state(view_socket: &Path) -> AgentBrowserState {
    let path = state_path_for_view(view_socket);
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn lock_path_for_view(view_socket: &Path) -> PathBuf {
    view_socket.parent().map_or_else(
        || PathBuf::from(AGENT_BROWSER_LOCK),
        |dir| dir.join(AGENT_BROWSER_LOCK),
    )
}

fn acquire_state_lock(view_socket: &Path) -> Result<File> {
    let lock_path = lock_path_for_view(view_socket);
    if let Some(dir) = lock_path.parent()
        && !dir.as_os_str().is_empty()
    {
        fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
    }
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&lock_path)
        .with_context(|| format!("open {}", lock_path.display()))?;
    file.lock()
        .with_context(|| format!("lock {}", lock_path.display()))?;
    Ok(file)
}

fn write_state_unlocked(view_socket: &Path, state: &AgentBrowserState) -> Result<()> {
    let path = state_path_for_view(view_socket);
    if let Some(dir) = path.parent()
        && !dir.as_os_str().is_empty()
    {
        fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
    }
    let seq = WRITE_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_extension(format!("json.{}.{seq}.tmp", std::process::id()));
    let body = serde_json::to_vec_pretty(state)?;
    fs::write(&tmp, body).with_context(|| format!("write {}", tmp.display()))?;
    if let Err(err) = fs::rename(&tmp, &path) {
        let _ = fs::remove_file(&tmp);
        return Err(err).with_context(|| format!("replace {}", path.display()));
    }
    Ok(())
}

/// Writes `<run_dir>/agent-browser.json` atomically (`flock` + unique `tmp` + `rename`).
pub fn write_state(view_socket: &Path, state: &AgentBrowserState) -> Result<()> {
    let _lock = acquire_state_lock(view_socket)?;
    write_state_unlocked(view_socket, state)
}

/// Immediately pauses agent browser control for this profile's run directory.
pub fn pause_agent(view_socket: &Path) -> Result<AgentBrowserState> {
    let _lock = acquire_state_lock(view_socket)?;
    let mut state = read_state(view_socket);
    state.paused = true;
    write_state_unlocked(view_socket, &state)?;
    Ok(state)
}

/// Resumes agent browser control for this profile's run directory.
pub fn resume_agent(view_socket: &Path) -> Result<AgentBrowserState> {
    let _lock = acquire_state_lock(view_socket)?;
    let mut state = read_state(view_socket);
    state.paused = false;
    write_state_unlocked(view_socket, &state)?;
    Ok(state)
}

/// Records an active agent action timestamp after verifying the profile is not paused.
pub fn record_action(view_socket: &Path, action: &str) -> Result<()> {
    let _lock = acquire_state_lock(view_socket)?;
    let mut state = read_state(view_socket);
    if state.paused {
        bail!("Agent browser control is paused by the user. Resume it in the browser window first.");
    }
    state.last_action_at_ms = Some(now_ms());
    state.last_action = Some(action.to_owned());
    write_state_unlocked(view_socket, &state)
}

/// Ensures agent browser control is enabled and not paused, and records `action`.
pub fn ensure_allowed_and_record(
    id: &ProfileId,
    view_socket: &Path,
    enabled: bool,
    action: &str,
) -> Result<()> {
    if !enabled {
        bail!(
            "Agent browser control is disabled for profile '{id}'. Enable it in Profile → Browser → Allow AI agent control."
        );
    }
    if read_state(view_socket).paused {
        bail!("Agent browser control is paused by the user. Resume it in the browser window first.");
    }
    record_action(view_socket, action)
}

/// Persistent per-profile RFB session cache for long-lived `anclav mcp` servers.
/// Reuses one RFB connection + cursor position + last screenshot dimensions per
/// profile, auto-reconnecting on broken sockets and dropping immediately on pause
/// or opt-in revocation.
#[derive(Debug, Default)]
pub struct RfbSessionPool {
    sessions: HashMap<ProfileId, CachedSession>,
    last_screenshots: HashMap<ProfileId, (PathBuf, ScreenshotMeta)>,
}

#[derive(Debug)]
struct CachedSession {
    socket: PathBuf,
    rfb: RfbSession,
}

impl RfbSessionPool {
    pub fn new() -> Self {
        Self::default()
    }

    /// Drops any open RFB session and remembered screenshot metadata for `id` immediately.
    pub fn drop_profile(&mut self, id: &ProfileId) {
        self.sessions.remove(id);
        self.last_screenshots.remove(id);
    }

    /// Ensures the profile is enabled & not paused, records the action, and runs
    /// `f` against a persistent RFB session (reconnecting transparently if an
    /// idle socket died, and retrying once on mid-action transport errors only
    /// for idempotent read-only actions).
    pub fn with_session<T>(
        &mut self,
        id: &ProfileId,
        view_socket: &Path,
        enabled: bool,
        action: &str,
        mut f: impl FnMut(&mut RfbSession) -> Result<T>,
    ) -> Result<T> {
        if !enabled || read_state(view_socket).paused {
            self.drop_profile(id);
        }
        ensure_allowed_and_record(id, view_socket, enabled, action)?;

        let mut reused_cached = false;
        let mut drop_cached = false;
        if let Some(cached) = self.sessions.get_mut(id) {
            if cached.socket == view_socket && cached.rfb.is_alive() {
                reused_cached = true;
            } else {
                if cached.socket == view_socket
                    && let Some(meta) = cached.rfb.last_screenshot()
                {
                    self.last_screenshots
                        .insert(id.clone(), (view_socket.to_path_buf(), meta));
                }
                drop_cached = true;
            }
        }
        if drop_cached {
            self.sessions.remove(id);
        }
        if !reused_cached {
            self.connect_session(id, view_socket)?;
        }

        match self.run_on_cached(id, view_socket, &mut f) {
            Ok(val) => Ok(val),
            Err(err) if !is_transport_error(&err) => Err(err),
            Err(err) => {
                self.sessions.remove(id);
                if !reused_cached || !is_idempotent_action(action) {
                    return Err(err);
                }
                self.connect_session(id, view_socket)?;
                match self.run_on_cached(id, view_socket, &mut f) {
                    Ok(val) => Ok(val),
                    Err(retry_err) => {
                        if is_transport_error(&retry_err) {
                            self.sessions.remove(id);
                        }
                        Err(retry_err)
                    }
                }
            }
        }
    }

    fn connect_session(&mut self, id: &ProfileId, view_socket: &Path) -> Result<()> {
        let mut rfb = RfbSession::connect(view_socket)?;
        let matching_meta = self.last_screenshots.get(id).and_then(|(sock, meta)| {
            (sock == view_socket && rfb.screen_size() == (meta.screen_width, meta.screen_height))
                .then_some(*meta)
        });
        if let Some(meta) = matching_meta {
            rfb.restore_last_screenshot(meta);
        } else {
            self.last_screenshots.remove(id);
        }
        self.sessions.insert(
            id.clone(),
            CachedSession {
                socket: view_socket.to_path_buf(),
                rfb,
            },
        );
        Ok(())
    }

    fn run_on_cached<T>(
        &mut self,
        id: &ProfileId,
        view_socket: &Path,
        f: &mut impl FnMut(&mut RfbSession) -> Result<T>,
    ) -> Result<T> {
        let Some(cached) = self.sessions.get_mut(id) else {
            bail!("failed to initialize RFB session");
        };
        let res = f(&mut cached.rfb);
        if let Some(meta) = cached.rfb.last_screenshot() {
            self.last_screenshots
                .insert(id.clone(), (view_socket.to_path_buf(), meta));
        }
        res
    }

    /// Resolves `(x, y)` in either `"image"` (default when a screenshot was taken
    /// on this session) or `"screen"` space into clamped native X11 coordinates.
    pub fn resolve_xy(
        rfb: &RfbSession,
        x: u16,
        y: u16,
        space: Option<CoordinateSpace>,
    ) -> Result<(u16, u16)> {
        let (sw, sh) = rfb.screen_size();
        let meta = match rfb.last_screenshot() {
            Some(m) if m.screen_width == sw && m.screen_height == sh => m,
            _ => ScreenshotMeta {
                image_width: sw,
                image_height: sh,
                screen_width: sw,
                screen_height: sh,
            },
        };
        let effective = space.unwrap_or(CoordinateSpace::Image);
        meta.resolve_point(x, y, effective)
    }

    /// Convenience helper for screenshot capture.
    pub fn screenshot(
        &mut self,
        id: &ProfileId,
        view_socket: &Path,
        enabled: bool,
        max_width: Option<u16>,
        format: ImageFormat,
        quality: u8,
    ) -> Result<CapturedScreenshot> {
        self.with_session(id, view_socket, enabled, "screenshot", |rfb| {
            rfb.screenshot(max_width, format, quality)
        })
    }

    /// Convenience helper for click with coordinate-space resolution.
    #[allow(clippy::too_many_arguments)]
    pub fn click(
        &mut self,
        id: &ProfileId,
        view_socket: &Path,
        enabled: bool,
        x: u16,
        y: u16,
        space: Option<CoordinateSpace>,
        button: MouseButton,
        count: u8,
        modifiers: &[String],
        steps: u8,
    ) -> Result<(u16, u16)> {
        self.with_session(id, view_socket, enabled, "click", |rfb| {
            let (sx, sy) = Self::resolve_xy(rfb, x, y, space)?;
            rfb.click(sx, sy, button, count, modifiers, steps)?;
            Ok((sx, sy))
        })
    }
}

fn is_transport_error(err: &anyhow::Error) -> bool {
    err.chain()
        .any(|e| e.is::<std::io::Error>() || e.is::<crate::rfb_wire::WireError>())
}

fn is_idempotent_action(action: &str) -> bool {
    matches!(
        action,
        "screenshot" | "clipboard-get" | "clipboard_get" | "state" | "status"
    )
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}
