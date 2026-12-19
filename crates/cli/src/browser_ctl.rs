//! CLI subcommands for zero-footprint browser automation & agent pause/resume
//! (`anclav browser status|screenshot|move|click|scroll|type|key|clipboard-set|stop-agent|resume-agent`).

use std::path::PathBuf;

use anclav_app::{BrowserStatus, MachineRuntime, ProfileStore, RuntimeStatus};
use anclav_domain::ProfileId;
use anclav_vmm_client::agent_browser::{RfbSessionPool, pause_agent, read_state, resume_agent};
use anclav_vmm_client::rfb::MouseButton;
use anclav_vmm_client::rfb_image::{CoordinateSpace, ImageFormat};
use anyhow::{Context, Result, bail};
use serde_json::json;

use crate::ctx::Ctx;

#[derive(clap::Subcommand, Debug)]
pub(crate) enum CtlCmd {
    /// Inspect browser and AI agent control status as JSON.
    Status { id: String },
    /// Capture a screenshot of the running browser into a file.
    Screenshot {
        id: String,
        #[arg(long, short = 'o')]
        out: PathBuf,
        #[arg(long, default_value_t = 1280)]
        max_width: u16,
        #[arg(long, default_value = "png")]
        format: String,
        #[arg(long, default_value_t = 85)]
        quality: u8,
    },
    /// Move the browser pointer smoothly to (x, y).
    Move {
        id: String,
        x: u16,
        y: u16,
        #[arg(long, default_value_t = 6)]
        steps: u8,
    },
    /// Click at (x, y) inside the running browser.
    Click {
        id: String,
        x: u16,
        y: u16,
        #[arg(long, default_value = "left")]
        button: String,
        #[arg(long, default_value_t = 1)]
        count: u8,
        #[arg(long)]
        modifier: Vec<String>,
        #[arg(long, default_value_t = 6)]
        steps: u8,
    },
    /// Scroll the mouse wheel at (x, y).
    Scroll {
        id: String,
        x: u16,
        y: u16,
        #[arg(long, default_value_t = 0, allow_hyphen_values = true)]
        dx: i16,
        #[arg(long, default_value_t = 0, allow_hyphen_values = true)]
        dy: i16,
    },
    /// Type text into the focused browser element (UTF-8 supported via clipboard).
    Type {
        id: String,
        text: String,
        #[arg(long)]
        via_clipboard: Option<bool>,
        #[arg(long, default_value_t = 12)]
        delay_ms: u16,
    },
    /// Press a named key or shortcut chord (e.g. Enter, Tab, Ctrl+L, Alt+Left).
    Key { id: String, key: String },
    /// Write UTF-8 text into the guest browser clipboard.
    ClipboardSet { id: String, text: String },
    /// Immediately pause AI agent control for this profile's browser.
    StopAgent { id: String },
    /// Resume paused AI agent control for this profile's browser.
    ResumeAgent { id: String },
}

#[allow(clippy::too_many_lines)]
pub(crate) fn run(ctx: &Ctx, cmd: CtlCmd) -> Result<()> {
    match cmd {
        CtlCmd::Status { id } => {
            let pid = ProfileId::try_from(id.as_str())?;
            let (enabled, vm_running, browser_running, socket) = inspect(ctx, &pid)?;
            let st = read_state(&socket).into_status(enabled);
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "id": pid.as_str(),
                    "running": vm_running,
                    "browser_running": browser_running,
                    "agent_control": st.enabled,
                    "paused": st.paused,
                    "active": st.active,
                    "last_action_at_ms": st.last_action_at_ms,
                    "last_action": st.last_action,
                }))?
            );
        }
        CtlCmd::StopAgent { id } => {
            let pid = ProfileId::try_from(id.as_str())?;
            ctx.prepare_secrets_for_profile_id(&pid);
            let socket = ctx.runtime.view_socket(&pid);
            pause_agent(&socket)?;
            println!("agent browser control paused for {pid}");
        }
        CtlCmd::ResumeAgent { id } => {
            let pid = ProfileId::try_from(id.as_str())?;
            ctx.prepare_secrets_for_profile_id(&pid);
            let socket = ctx.runtime.view_socket(&pid);
            resume_agent(&socket)?;
            println!("agent browser control resumed for {pid}");
        }
        CtlCmd::Screenshot {
            id,
            out,
            max_width,
            format,
            quality,
        } => {
            let pid = ProfileId::try_from(id.as_str())?;
            let (enabled, socket) = require_running(ctx, &pid)?;
            let fmt = match format.as_str() {
                "png" => ImageFormat::Png,
                "jpeg" | "jpg" => ImageFormat::Jpeg,
                other => bail!("unsupported format '{other}' (expected png or jpeg)"),
            };
            let mut pool = RfbSessionPool::new();
            let cap = pool.screenshot(&pid, &socket, enabled, Some(max_width), fmt, quality)?;
            std::fs::write(&out, &cap.bytes)
                .with_context(|| format!("write screenshot to {}", out.display()))?;
            println!(
                "{} ({}x{}, screen {}x{})",
                out.display(),
                cap.meta.image_width,
                cap.meta.image_height,
                cap.meta.screen_width,
                cap.meta.screen_height
            );
        }
        CtlCmd::Move { id, x, y, steps } => {
            let pid = ProfileId::try_from(id.as_str())?;
            let (enabled, socket) = require_running(ctx, &pid)?;
            let mut pool = RfbSessionPool::new();
            pool.with_session(&pid, &socket, enabled, "move", |rfb| {
                rfb.move_pointer(x, y, steps)
            })?;
        }
        CtlCmd::Click {
            id,
            x,
            y,
            button,
            count,
            modifier,
            steps,
        } => {
            let pid = ProfileId::try_from(id.as_str())?;
            let (enabled, socket) = require_running(ctx, &pid)?;
            let btn = match button.as_str() {
                "left" => MouseButton::Left,
                "middle" => MouseButton::Middle,
                "right" => MouseButton::Right,
                other => bail!("unknown button '{other}' (expected left, middle, or right)"),
            };
            let mut pool = RfbSessionPool::new();
            pool.click(
                &pid,
                &socket,
                enabled,
                x,
                y,
                Some(CoordinateSpace::Screen),
                btn,
                count,
                &modifier,
                steps,
            )?;
        }
        CtlCmd::Scroll { id, x, y, dx, dy } => {
            let pid = ProfileId::try_from(id.as_str())?;
            let (enabled, socket) = require_running(ctx, &pid)?;
            let mut pool = RfbSessionPool::new();
            pool.with_session(&pid, &socket, enabled, "scroll", |rfb| rfb.scroll(x, y, dx, dy))?;
        }
        CtlCmd::Type {
            id,
            text,
            via_clipboard,
            delay_ms,
        } => {
            let pid = ProfileId::try_from(id.as_str())?;
            let (enabled, socket) = require_running(ctx, &pid)?;
            let mut pool = RfbSessionPool::new();
            pool.with_session(&pid, &socket, enabled, "type", |rfb| {
                rfb.type_text(&text, via_clipboard, delay_ms)
            })?;
        }
        CtlCmd::Key { id, key } => {
            let pid = ProfileId::try_from(id.as_str())?;
            let (enabled, socket) = require_running(ctx, &pid)?;
            let mut pool = RfbSessionPool::new();
            pool.with_session(&pid, &socket, enabled, "key", |rfb| rfb.press_key(&key))?;
        }
        CtlCmd::ClipboardSet { id, text } => {
            let pid = ProfileId::try_from(id.as_str())?;
            let (enabled, socket) = require_running(ctx, &pid)?;
            let mut pool = RfbSessionPool::new();
            pool.with_session(&pid, &socket, enabled, "clipboard_set", |rfb| {
                rfb.clipboard_set(&text)
            })?;
        }
    }
    Ok(())
}

fn inspect(ctx: &Ctx, id: &ProfileId) -> Result<(bool, bool, bool, PathBuf)> {
    let profile = ctx
        .profiles
        .load(id)
        .map_err(anyhow::Error::from_boxed)?
        .ok_or_else(|| anyhow::anyhow!("profile '{id}' not found"))?;
    ctx.prepare_secrets_for_profile(&profile);
    let enabled = profile
        .browser
        .as_ref()
        .is_some_and(anclav_domain::BrowserPersona::agent_control);
    let st = ctx
        .runtime
        .reported_status_for(&profile)
        .map_err(anyhow::Error::from_boxed)?;
    let (vm_running, browser_running) = match st {
        RuntimeStatus::Running { browser, .. } => {
            (true, matches!(browser, Some(BrowserStatus::Running { .. })))
        }
        RuntimeStatus::Stopped { .. } => (false, false),
    };
    Ok((enabled, vm_running, browser_running, ctx.runtime.view_socket(id)))
}

fn require_running(ctx: &Ctx, id: &ProfileId) -> Result<(bool, PathBuf)> {
    let (enabled, vm_running, browser_running, socket) = inspect(ctx, id)?;
    if !vm_running {
        bail!("profile '{id}' is stopped");
    }
    if !browser_running {
        bail!("browser is not running in profile '{id}'");
    }
    let _ = ctx.runtime.browser_viewer(id, true);
    Ok((enabled, socket))
}
