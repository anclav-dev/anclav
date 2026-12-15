//! MCP handler for the consolidated `browser` tool (ADR 0031): zero-footprint
//! inspection and native RFB/X11 input on a profile's existing Camoufox window.

use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use anclav_app::{BrowserStatus, MachineRuntime, ProfileStore, RuntimeStatus};
use anclav_domain::{BrowserPage, BrowserUrl, ProfileId};
use anclav_vmm_client::agent_browser::{RfbSessionPool, read_state, record_action};
use anclav_vmm_client::rfb::{CapturedScreenshot, MouseButton};
use anclav_vmm_client::rfb_image::{CoordinateSpace, ImageFormat};
use anyhow::{Result, bail};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Map, Value, json};

use crate::ctx::Ctx;
use crate::mcp::browser_lease::renew_browser_viewer;
use crate::mcp::protocol::{ToolOutput, opt_bool, opt_i64, opt_str, opt_str_vec, opt_u64, req_str};

const OPEN_TIMEOUT: Duration = Duration::from_secs(45);
const OPEN_POLL: Duration = Duration::from_millis(120);
const DEFAULT_MAX_WIDTH: u16 = 1280;
const DEFAULT_JPEG_QUALITY: u8 = 80;

struct Call<'a> {
    ctx: &'a Ctx,
    pool: &'a mut RfbSessionPool,
    id: &'a ProfileId,
    args: &'a Map<String, Value>,
}

pub(crate) fn handle_browser(
    ctx: &Ctx,
    pool: &mut RfbSessionPool,
    args: &Map<String, Value>,
) -> Result<ToolOutput> {
    let action = req_str(args, "action")?;
    let id = ProfileId::try_from(req_str(args, "id")?)?;
    let mut c = Call {
        ctx,
        pool,
        id: &id,
        args,
    };
    match action {
        "status" => status(c.ctx, c.id).map(ToolOutput::Json),
        "open" => open(&mut c),
        "screenshot" => screenshot(&mut c),
        "move" => move_pointer(&mut c),
        "click" => click(&mut c),
        "scroll" => scroll(&mut c),
        "type" => type_text(&mut c),
        "key" => press_key(&mut c),
        "clipboard_set" => clipboard_set(&mut c),
        "wait" => wait_action(&mut c),
        other => bail!("unknown browser action '{other}'"),
    }
}

struct Target {
    socket: PathBuf,
    enabled: bool,
    vm_running: bool,
    browser_running: bool,
}

fn inspect_target(ctx: &Ctx, id: &ProfileId) -> Result<Target> {
    let profile = ctx
        .profiles
        .load(id)
        .map_err(anyhow::Error::from_boxed)?
        .ok_or_else(|| anyhow::anyhow!("profile '{id}' not found"))?;
    let enabled = profile
        .browser
        .as_ref()
        .is_some_and(anclav_domain::BrowserPersona::agent_control);
    if !profile.location.is_local() {
        ctx.prepare_secrets_noninteractive()?;
    }
    let status = ctx
        .runtime
        .status_for(&profile)
        .map_err(anyhow::Error::from_boxed)?;
    let (vm_running, browser_running) = match status {
        RuntimeStatus::Running { browser, .. } => {
            (true, matches!(browser, Some(BrowserStatus::Running { .. })))
        }
        RuntimeStatus::Stopped { .. } => (false, false),
    };
    let socket = ctx.runtime.view_socket(id);
    Ok(Target {
        socket,
        enabled,
        vm_running,
        browser_running,
    })
}

fn require_ready(ctx: &Ctx, pool: &mut RfbSessionPool, id: &ProfileId) -> Result<Target> {
    let target = inspect_target(ctx, id)?;
    if !target.enabled {
        pool.drop_profile(id);
        bail!(
            "Agent browser control is disabled for profile '{id}'. Enable it in Profile → Browser → Allow AI agent control."
        );
    }
    if !target.vm_running {
        pool.drop_profile(id);
        bail!("Profile '{id}' is stopped. Start it before controlling the browser.");
    }
    if !target.browser_running {
        pool.drop_profile(id);
        bail!("Browser is not running in profile '{id}'. Call browser action 'open' first.");
    }
    renew_browser_viewer(ctx, id);
    Ok(target)
}

fn status(ctx: &Ctx, id: &ProfileId) -> Result<Value> {
    let target = inspect_target(ctx, id)?;
    let runtime_status = read_state(&target.socket).into_status(target.enabled);
    Ok(json!({
        "id": id.as_str(),
        "running": target.vm_running,
        "browser_running": target.browser_running,
        "agent_control": runtime_status.enabled,
        "paused": runtime_status.paused,
        "active": runtime_status.active,
        "last_action_at_ms": runtime_status.last_action_at_ms,
        "last_action": runtime_status.last_action,
    }))
}

fn open(c: &mut Call<'_>) -> Result<ToolOutput> {
    let target = inspect_target(c.ctx, c.id)?;
    if !target.enabled {
        c.pool.drop_profile(c.id);
        bail!(
            "Agent browser control is disabled for profile '{}'. Enable it in Profile → Browser → Allow AI agent control.",
            c.id
        );
    }
    if !target.vm_running {
        bail!(
            "Profile '{}' is stopped. Start it before opening the browser.",
            c.id
        );
    }
    record_action(&target.socket, "open")?;
    let url = opt_str(c.args, "url")?;
    let page = url
        .map(|u| BrowserUrl::try_from(u.to_owned()).map(BrowserPage::Web))
        .transpose()?;
    let svc = c.ctx.browser();
    svc.open(c.id, page, &mut rand::rng())?;
    renew_browser_viewer(c.ctx, c.id);

    let deadline = Instant::now();
    loop {
        match c.ctx.runtime.status(c.id).map_err(anyhow::Error::from_boxed)? {
            RuntimeStatus::Running {
                browser: Some(BrowserStatus::Running { .. }),
                ..
            } => break,
            RuntimeStatus::Running {
                browser: Some(BrowserStatus::Failed { error, .. }),
                ..
            } => bail!("browser failed to start: {error}"),
            _ if deadline.elapsed() > OPEN_TIMEOUT => {
                bail!("browser did not become ready within {} s", OPEN_TIMEOUT.as_secs())
            }
            _ => thread::sleep(OPEN_POLL),
        }
    }
    if opt_bool(c.args, "screenshot")?.unwrap_or(false) {
        let cap = capture(c, &target)?;
        return Ok(to_image_output(c.id, "open", &cap, json!({ "url": url })));
    }
    Ok(ToolOutput::Json(json!({
        "id": c.id.as_str(),
        "browser_running": true,
        "url": url,
    })))
}

fn screenshot(c: &mut Call<'_>) -> Result<ToolOutput> {
    let target = require_ready(c.ctx, c.pool, c.id)?;
    let cap = capture(c, &target)?;
    Ok(to_image_output(c.id, "screenshot", &cap, json!({})))
}

fn move_pointer(c: &mut Call<'_>) -> Result<ToolOutput> {
    let target = require_ready(c.ctx, c.pool, c.id)?;
    let (x, y) = req_xy(c.args)?;
    let space = parse_space(c.args)?;
    let steps = parse_u8(c.args, "steps", 6, 0, 24)?;
    let (sx, sy) = c
        .pool
        .with_session(c.id, &target.socket, target.enabled, "move", |rfb| {
            let (sx, sy) = RfbSessionPool::resolve_xy(rfb, x, y, space)?;
            rfb.move_pointer(sx, sy, steps)?;
            Ok((sx, sy))
        })?;
    maybe_screenshot(c, &target, "move", json!({ "x": sx, "y": sy }))
}

fn click(c: &mut Call<'_>) -> Result<ToolOutput> {
    let target = require_ready(c.ctx, c.pool, c.id)?;
    let (x, y) = req_xy(c.args)?;
    let space = parse_space(c.args)?;
    let button = match opt_str(c.args, "button")?.unwrap_or("left") {
        "left" => MouseButton::Left,
        "middle" => MouseButton::Middle,
        "right" => MouseButton::Right,
        other => bail!("unknown button '{other}' (expected left, middle, or right)"),
    };
    let count = parse_u8(c.args, "count", 1, 1, 3)?;
    let steps = parse_u8(c.args, "steps", 6, 0, 24)?;
    let modifiers = opt_str_vec(c.args, "modifiers")?;
    let (sx, sy) = c.pool.click(
        c.id,
        &target.socket,
        target.enabled,
        x,
        y,
        space,
        button,
        count,
        &modifiers,
        steps,
    )?;
    maybe_screenshot(c, &target, "click", json!({ "x": sx, "y": sy, "count": count }))
}

fn scroll(c: &mut Call<'_>) -> Result<ToolOutput> {
    let target = require_ready(c.ctx, c.pool, c.id)?;
    let (x, y) = req_xy(c.args)?;
    let space = parse_space(c.args)?;
    let dx = parse_delta(c.args, "delta_x")?;
    let dy = parse_delta(c.args, "delta_y")?;
    let (sx, sy) = c
        .pool
        .with_session(c.id, &target.socket, target.enabled, "scroll", |rfb| {
            let (sx, sy) = RfbSessionPool::resolve_xy(rfb, x, y, space)?;
            rfb.scroll(sx, sy, dx, dy)?;
            Ok((sx, sy))
        })?;
    maybe_screenshot(
        c,
        &target,
        "scroll",
        json!({ "x": sx, "y": sy, "delta_x": dx, "delta_y": dy }),
    )
}

fn type_text(c: &mut Call<'_>) -> Result<ToolOutput> {
    let target = require_ready(c.ctx, c.pool, c.id)?;
    let text = req_str(c.args, "text")?;
    let via_clipboard = opt_bool(c.args, "via_clipboard")?;
    let delay_ms = u16::from(parse_u8(c.args, "delay_ms", 12, 0, 100)?);
    c.pool
        .with_session(c.id, &target.socket, target.enabled, "type", |rfb| {
            rfb.type_text(text, via_clipboard, delay_ms)
        })?;
    maybe_screenshot(c, &target, "type", json!({ "chars": text.chars().count() }))
}

fn press_key(c: &mut Call<'_>) -> Result<ToolOutput> {
    let target = require_ready(c.ctx, c.pool, c.id)?;
    let key = req_str(c.args, "key")?;
    c.pool
        .with_session(c.id, &target.socket, target.enabled, "key", |rfb| {
            rfb.press_key(key)
        })?;
    maybe_screenshot(c, &target, "key", json!({ "key": key }))
}

fn clipboard_set(c: &mut Call<'_>) -> Result<ToolOutput> {
    let target = require_ready(c.ctx, c.pool, c.id)?;
    let text = req_str(c.args, "text")?;
    c.pool
        .with_session(c.id, &target.socket, target.enabled, "clipboard_set", |rfb| {
            rfb.clipboard_set(text)
        })?;
    Ok(ToolOutput::Json(
        json!({ "id": c.id.as_str(), "ok": true, "bytes": text.len() }),
    ))
}

fn wait_action(c: &mut Call<'_>) -> Result<ToolOutput> {
    let target = require_ready(c.ctx, c.pool, c.id)?;
    let ms = opt_u64(c.args, "ms")?.unwrap_or(500).clamp(100, 15_000);
    record_action(&target.socket, "wait")?;
    thread::sleep(Duration::from_millis(ms));
    maybe_screenshot(c, &target, "wait", json!({ "ms": ms }))
}

fn capture(c: &mut Call<'_>, target: &Target) -> Result<CapturedScreenshot> {
    let max_width = match opt_u64(c.args, "max_width")? {
        Some(v) => Some(u16::try_from(v.clamp(320, 3840)).unwrap_or(DEFAULT_MAX_WIDTH)),
        None => Some(DEFAULT_MAX_WIDTH),
    };
    let format = match opt_str(c.args, "format")?.unwrap_or("jpeg") {
        "jpeg" | "jpg" => ImageFormat::Jpeg,
        "png" => ImageFormat::Png,
        other => bail!("unsupported format '{other}' (expected jpeg or png)"),
    };
    let quality = parse_u8(c.args, "quality", DEFAULT_JPEG_QUALITY, 30, 95)?;
    c.pool
        .screenshot(c.id, &target.socket, target.enabled, max_width, format, quality)
}

fn maybe_screenshot(c: &mut Call<'_>, target: &Target, action: &str, extra: Value) -> Result<ToolOutput> {
    if opt_bool(c.args, "screenshot")?.unwrap_or(false) {
        let cap = capture(c, target)?;
        return Ok(to_image_output(c.id, action, &cap, extra));
    }
    let mut obj = match extra {
        Value::Object(m) => m,
        _ => Map::new(),
    };
    obj.insert("id".into(), Value::String(c.id.as_str().to_owned()));
    obj.insert("ok".into(), Value::Bool(true));
    Ok(ToolOutput::Json(Value::Object(obj)))
}

fn to_image_output(id: &ProfileId, action: &str, cap: &CapturedScreenshot, extra: Value) -> ToolOutput {
    let mut meta = match extra {
        Value::Object(m) => m,
        _ => Map::new(),
    };
    meta.insert("id".into(), Value::String(id.as_str().to_owned()));
    meta.insert("action".into(), Value::String(action.to_owned()));
    meta.insert("image_width".into(), json!(cap.meta.image_width));
    meta.insert("image_height".into(), json!(cap.meta.image_height));
    meta.insert("screen_width".into(), json!(cap.meta.screen_width));
    meta.insert("screen_height".into(), json!(cap.meta.screen_height));
    meta.insert("scale".into(), json!(cap.meta.scale()));
    meta.insert("coordinate_space".into(), json!("image"));
    ToolOutput::Image {
        meta: Value::Object(meta),
        mime_type: cap.mime_type.to_owned(),
        base64: STANDARD.encode(&cap.bytes),
    }
}

fn req_xy(args: &Map<String, Value>) -> Result<(u16, u16)> {
    let x = opt_u64(args, "x")?.ok_or_else(|| anyhow::anyhow!("missing required parameter 'x'"))?;
    let y = opt_u64(args, "y")?.ok_or_else(|| anyhow::anyhow!("missing required parameter 'y'"))?;
    let x = u16::try_from(x).map_err(|_| anyhow::anyhow!("'x' out of range"))?;
    let y = u16::try_from(y).map_err(|_| anyhow::anyhow!("'y' out of range"))?;
    Ok((x, y))
}

fn parse_space(args: &Map<String, Value>) -> Result<Option<CoordinateSpace>> {
    match opt_str(args, "coordinate_space")? {
        None => Ok(None),
        Some("image") => Ok(Some(CoordinateSpace::Image)),
        Some("screen") => Ok(Some(CoordinateSpace::Screen)),
        Some(other) => bail!("invalid coordinate_space '{other}' (expected image or screen)"),
    }
}

fn parse_u8(args: &Map<String, Value>, key: &str, default: u8, min: u8, max: u8) -> Result<u8> {
    let Some(raw) = opt_u64(args, key)? else {
        return Ok(default);
    };
    let clamped = raw.clamp(u64::from(min), u64::from(max));
    Ok(u8::try_from(clamped).unwrap_or(default))
}

fn parse_delta(args: &Map<String, Value>, key: &str) -> Result<i16> {
    let Some(raw) = opt_i64(args, key)? else {
        return Ok(0);
    };
    let clamped = raw.clamp(-20, 20);
    Ok(i16::try_from(clamped).unwrap_or(0))
}
