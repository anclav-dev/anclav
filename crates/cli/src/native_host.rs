//! `anclav native-host`: Chromium/Firefox Native Messaging host over stdio
//! (u32 little-endian length prefix + UTF-8 JSON body, strictly capped at 1 MiB)
//! and `install`/`uninstall` subcommands for managing host manifests.

use std::cell::OnceCell;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use anclav_app::{
    BrowserCap, BrowserTransferService, MachinePhase, MachineRuntime, ProfileStore, RuntimeStatus,
    SessionTransferRequest, SessionTransferResult, StagedTransfer, generate_transfer_id,
    summarize_staged_domains, validate_transfer_parts,
};
use anclav_domain::Profile;
use anclav_store_fs::native_host::{extension_copy_version, record_extension_contact};
use anclav_store_fs::{FsStagedTransferStore, Layout};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use crate::ctx::Ctx;

#[path = "native_host_caller.rs"]
mod caller;
#[path = "native_host_parse.rs"]
mod parse;

use parse::{StageTransferRequest, parse_stage_request, parse_transfer_request};

/// Strict 1 MiB cap on inbound and outbound Native Messaging frames to prevent memory exhaustion.
pub const MAX_MESSAGE_BYTES: usize = 1 << 20;
/// Width of the Native Messaging little-endian length prefix.
const HEADER_LEN: usize = 4;
/// macOS desktop app bundle identifier used as fallback when bringing anclav.app forward.
#[cfg(target_os = "macos")]
const DESKTOP_BUNDLE_ID: &str = "app.anclav.desktop";

#[derive(clap::Args, Debug)]
pub struct NativeHostArgs {
    #[command(subcommand)]
    pub cmd: Option<NativeHostCmd>,
    /// Extra positional arguments passed by Chrome/Firefox when spawning the host.
    #[arg(hide = true)]
    _caller_args: Vec<String>,
}

#[derive(clap::Subcommand, Debug)]
pub enum NativeHostCmd {
    /// Register the Native Messaging host manifest for Chrome, Brave, Chromium and Firefox.
    Install {
        /// 32-character Chromium extension ID (required to register Chrome/Brave/Chromium).
        #[arg(long)]
        chrome_id: Option<String>,
        /// Firefox add-on ID to let in (defaults to this computer's own random id,
        /// kept in the data directory; set it as the add-on's `gecko.id`).
        #[arg(long)]
        firefox_id: Option<String>,
    },
    /// Remove installed Native Messaging host manifests and wrapper script.
    Uninstall,
}

/// Minimal profile metadata exposed to the browser extension (never secrets or host paths).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProfileSummary {
    pub id: String,
    pub name: String,
    pub has_browser: bool,
    pub running: bool,
}

/// Summary returned after staging a local session transfer for desktop review.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StageTransferResult {
    pub transfer_id: String,
    pub cookie_count: usize,
    pub domain_count: usize,
}

/// Backend operations needed by the Native Messaging dispatcher.
pub(crate) trait HostBackend {
    fn list_profiles(&self) -> Result<Vec<ProfileSummary>>;
    fn transfer(&self, request: &SessionTransferRequest) -> Result<SessionTransferResult>;
    fn stage_transfer(&self, request: &StageTransferRequest) -> Result<StageTransferResult>;
    /// The version of the extension's copy the app keeps (what a reload of an
    /// extension loaded from it would bring).
    fn extension_version(&self) -> Option<String>;
    /// Keeps that the extension talked in `version` from the browser that
    /// started this host (`named`: the one the extension names itself).
    fn record_contact(&self, named: Option<&str>, version: &str);
}

/// Builds minimal, secret-free profile summaries for `list_profiles`.
pub(crate) fn profile_summaries(
    profiles: &[Profile],
    readiness: impl Fn(&Profile) -> (bool, bool),
) -> Vec<ProfileSummary> {
    profiles
        .iter()
        .map(|p| {
            let (has_browser, running) = readiness(p);
            ProfileSummary {
                id: p.id.as_str().to_owned(),
                name: p.name.as_str().to_owned(),
                has_browser,
                running,
            }
        })
        .collect()
}

/// Evaluates whether `profile` is ready for transfer given its browser capability
/// and runtime status (matching `BrowserService::check` and `BrowserService::ready`).
pub(crate) const fn transfer_readiness(cap: BrowserCap, status: &RuntimeStatus) -> (bool, bool) {
    let has_browser = matches!(cap, BrowserCap::Ready);
    let running = matches!(
        status,
        RuntimeStatus::Running {
            phase: MachinePhase::Ready,
            outdated: false,
            ..
        }
    );
    (has_browser, running)
}

/// Finds the enclosing `.app` bundle when `exe` lives at `.../anclav.app/Contents/MacOS/anclav`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn enclosing_app_bundle(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    if macos.file_name().and_then(|n| n.to_str()) != Some("MacOS") {
        return None;
    }
    let contents = macos.parent()?;
    if contents.file_name().and_then(|n| n.to_str()) != Some("Contents") {
        return None;
    }
    let app = contents.parent()?;
    (app.extension().and_then(|e| e.to_str()) == Some("app")).then(|| app.to_path_buf())
}

#[cfg(target_os = "macos")]
fn bring_desktop_app_to_front() {
    use std::process::{Command, Stdio};
    let mut cmd = Command::new("/usr/bin/open");
    if let Ok(exe) = std::env::current_exe()
        && let Some(bundle) = enclosing_app_bundle(&crate::ctx::canonical_exe(exe))
    {
        cmd.arg(bundle);
    } else {
        cmd.args(["-b", DESKTOP_BUNDLE_ID]);
    }
    let _ = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

#[cfg(not(target_os = "macos"))]
fn bring_desktop_app_to_front() {}

/// The host's backend: the data directory at once, the rest of the app (the
/// vault, the profiles) opened only for an operation that needs it, so a
/// version check never opens the vault.
struct LazyBackend {
    layout: Layout,
    ctx: OnceCell<Ctx>,
}

impl LazyBackend {
    fn ctx(&self) -> Result<&Ctx> {
        if let Some(ctx) = self.ctx.get() {
            return Ok(ctx);
        }
        let ctx = Ctx::new()?;
        Ok(self.ctx.get_or_init(|| ctx))
    }
}

impl HostBackend for LazyBackend {
    fn list_profiles(&self) -> Result<Vec<ProfileSummary>> {
        let ctx = self.ctx()?;
        let profiles = ctx
            .profiles
            .list()
            .map_err(anyhow::Error::from_boxed)
            .context("list profiles")?;
        let browser = ctx.browser();
        Ok(profile_summaries(&profiles, |p| {
            ctx.runtime.status(&p.id).map_or((false, false), |status| {
                transfer_readiness(browser.capability(p, &status), &status)
            })
        }))
    }

    fn transfer(&self, request: &SessionTransferRequest) -> Result<SessionTransferResult> {
        let browser = self.ctx()?.browser();
        let svc = BrowserTransferService::new(browser);
        Ok(svc.transfer(request, &mut rand::rng())?)
    }

    fn stage_transfer(&self, request: &StageTransferRequest) -> Result<StageTransferResult> {
        let (target_url, _) =
            validate_transfer_parts(request.url.as_deref(), &request.cookies, request.hints.as_ref())?;
        let domains = summarize_staged_domains(&request.cookies);
        let id = generate_transfer_id(&mut rand::rng());
        let created_at_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let staged = StagedTransfer {
            id: id.clone(),
            created_at_unix,
            source_url: target_url.map(|u| u.as_str().to_owned()),
            domains: domains.clone(),
            cookies: request.cookies.clone(),
            hints: request.hints.clone().unwrap_or_default(),
            preferred_profile_id: request.preferred_profile_id.clone(),
        };
        let ctx = self.ctx()?;
        let store = FsStagedTransferStore::new(ctx.layout.pending_transfers(), Arc::clone(&ctx.vault));
        store.save(&staged).context("save staged session transfer")?;
        bring_desktop_app_to_front();
        Ok(StageTransferResult {
            transfer_id: id,
            cookie_count: request.cookies.len(),
            domain_count: domains.len(),
        })
    }

    fn extension_version(&self) -> Option<String> {
        resolve_extension_version(
            std::env::var_os("ANCLAV_WIN_LOCALAPPDATA_WSL").as_deref(),
            self.layout.home(),
        )
    }

    fn record_contact(&self, named: Option<&str>, version: &str) {
        // Only a hint for Settings: a failure never fails the request.
        if let Some(browser) = caller::parent_browser().or(named) {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let _ = record_extension_contact(self.layout.home(), browser, version, now);
        }
    }
}

/// Serves Native Messaging requests on stdin/stdout until clean EOF.
pub fn serve_stdio() -> Result<()> {
    let backend = LazyBackend {
        layout: Layout::from_env(),
        ctx: OnceCell::new(),
    };
    serve(&mut io::stdin().lock(), &mut io::stdout().lock(), &backend)
}

/// Reads a single length-prefixed frame. Returns `Ok(None)` on clean EOF.
pub(crate) fn read_frame<R: Read>(reader: &mut R) -> Result<Option<Vec<u8>>> {
    let mut header = [0u8; HEADER_LEN];
    let mut got = 0;
    while got < HEADER_LEN {
        let n = reader.read(&mut header[got..]).context("read frame header")?;
        if n == 0 {
            if got == 0 {
                return Ok(None);
            }
            bail!("truncated native messaging length header");
        }
        got += n;
    }
    let len = u32::from_le_bytes(header) as usize;
    if len == 0 {
        bail!("empty native messaging frame");
    }
    if len > MAX_MESSAGE_BYTES {
        bail!(
            "native messaging message exceeds {} MiB limit",
            MAX_MESSAGE_BYTES >> 20
        );
    }
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body).context("read frame body")?;
    Ok(Some(body))
}

/// Writes a single length-prefixed frame and flushes stdout.
pub(crate) fn write_frame<W: Write>(writer: &mut W, payload: &[u8]) -> Result<()> {
    if payload.len() > MAX_MESSAGE_BYTES {
        bail!(
            "outbound native messaging response exceeds {} MiB limit",
            MAX_MESSAGE_BYTES >> 20
        );
    }
    let len = u32::try_from(payload.len()).context("frame length overflow")?;
    writer
        .write_all(&len.to_le_bytes())
        .context("write frame header")?;
    writer.write_all(payload).context("write frame body")?;
    writer.flush().context("flush frame")
}

/// Processes Native Messaging frames from `reader` and writes JSON responses to `writer`.
pub(crate) fn serve<R: Read, W: Write, B: HostBackend>(
    reader: &mut R,
    writer: &mut W,
    backend: &B,
) -> Result<()> {
    while let Some(bytes) = read_frame(reader)? {
        let response = match serde_json::from_slice::<Value>(&bytes) {
            Ok(msg) => dispatch(&msg, backend),
            Err(_) => error_json("invalid JSON request"),
        };
        let encoded = serde_json::to_vec(&response)?;
        write_frame(writer, &encoded)?;
    }
    Ok(())
}

/// Dispatches one parsed JSON message to the backend.
pub(crate) fn dispatch<B: HostBackend>(msg: &Value, backend: &B) -> Value {
    let Some(op) = msg.get("op").and_then(Value::as_str) else {
        return error_json("missing \"op\" field");
    };
    if matches!(op, "ping" | "list_profiles")
        && let Some(version) = msg.get("extVersion").and_then(Value::as_str)
    {
        backend.record_contact(msg.get("browser").and_then(Value::as_str), version);
    }
    match op {
        "ping" => json!({
            "ok": true,
            "version": env!("CARGO_PKG_VERSION"),
            "extensionVersion": backend.extension_version(),
        }),
        "list_profiles" => match backend.list_profiles() {
            Ok(profiles) => {
                let list: Vec<Value> = profiles
                    .into_iter()
                    .map(|p| json!({ "id": p.id, "name": p.name, "hasBrowser": p.has_browser, "running": p.running }))
                    .collect();
                json!({ "ok": true, "profiles": list, "extensionVersion": backend.extension_version() })
            }
            Err(e) => error_json(&e.to_string()),
        },
        "transfer" => match parse_transfer_request(msg).and_then(|req| backend.transfer(&req)) {
            Ok(res) => json!({
                "ok": true,
                "importedCookies": res.imported_cookies,
                "alignedFields": res.aligned_fields,
                "openedUrl": res.opened_url,
                "warnings": res.warnings,
            }),
            Err(e) => error_json(&e.to_string()),
        },
        "stage_transfer" => match parse_stage_request(msg).and_then(|req| backend.stage_transfer(&req)) {
            Ok(res) => json!({
                "ok": true,
                "transferId": res.transfer_id,
                "cookieCount": res.cookie_count,
                "domainCount": res.domain_count,
            }),
            Err(e) => error_json(&e.to_string()),
        },
        _ => error_json("unknown op"),
    }
}

/// Reads the browser extension's copy version, preferring Windows
/// `%LOCALAPPDATA%\anclav\browser-extension\manifest.json` (via
/// `ANCLAV_WIN_LOCALAPPDATA_WSL`) before falling back to `layout_home`.
pub(crate) fn resolve_extension_version(
    win_localappdata: Option<&std::ffi::OsStr>,
    layout_home: &Path,
) -> Option<String> {
    if let Some(val) = win_localappdata.filter(|v| !v.is_empty())
        && !val.to_string_lossy().contains('\0')
    {
        let base = PathBuf::from(val);
        if base.is_absolute()
            && !base
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
            && let Some(ver) = extension_copy_version(&base.join("anclav"))
        {
            return Some(ver);
        }
    }
    extension_copy_version(layout_home)
}

fn error_json(message: &str) -> Value {
    json!({ "ok": false, "error": message })
}

#[cfg(test)]
#[path = "native_host_tests.rs"]
mod tests;
