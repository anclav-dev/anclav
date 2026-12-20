//! CLI subcommands for zero-footprint browser automation & agent pause/resume
//! (`anclav browser status|screenshot|move|click|scroll|type|key|clipboard-set|stop-agent|resume-agent`).

use std::path::PathBuf;

use anclav_app::{BrowserStatus, MachineRuntime, ProfileStore, RuntimeStatus};
use anclav_domain::ProfileId;
use anclav_vmm_client::agent_browser::{
    RfbSessionPool, ensure_allowed_and_record, pause_agent, read_state, resume_agent,
};
use anclav_vmm_client::rfb::{MouseButton, text_uses_clipboard};
use anclav_vmm_client::rfb_image::{CoordinateSpace, ImageFormat};
use anyhow::{Context, Result, bail};
use serde_json::json;

use crate::browser_clipboard_hold::{run_holder, spawn_clipboard_holder, stop_clipboard_holder};
use crate::browser_guard::{check_key, check_limited, check_no_dialog, check_text};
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
    /// Internal background RFB Extended Clipboard owner for `anclav browser clipboard-set`.
    #[command(hide = true, name = "clipboard-hold")]
    ClipboardHold { socket: PathBuf },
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
            println!("{}", serde_json::to_string_pretty(&status_json(ctx, &pid)?)?);
        }
        CtlCmd::StopAgent { id } => {
            let pid = ProfileId::try_from(id.as_str())?;
            ctx.prepare_secrets_for_profile_id(&pid);
            let socket = ctx.runtime.view_socket(&pid);
            pause_agent(&socket)?;
            stop_clipboard_holder(&socket);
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
            let info = require_running(ctx, &pid)?;
            let fmt = match format.as_str() {
                "png" => ImageFormat::Png,
                "jpeg" | "jpg" => ImageFormat::Jpeg,
                other => bail!("unsupported format '{other}' (expected png or jpeg)"),
            };
            let mut pool = RfbSessionPool::new();
            let cap = pool.screenshot(&pid, &info.socket, info.enabled, Some(max_width), fmt, quality)?;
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
            let info = require_input(ctx, &pid)?;
            let mut pool = RfbSessionPool::new();
            pool.with_session(&pid, &info.socket, info.enabled, "move", |rfb| {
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
            let info = require_input(ctx, &pid)?;
            let btn = match button.as_str() {
                "left" => MouseButton::Left,
                "middle" => MouseButton::Middle,
                "right" => MouseButton::Right,
                other => bail!("unknown button '{other}' (expected left, middle, or right)"),
            };
            let mut pool = RfbSessionPool::new();
            pool.click(
                &pid,
                &info.socket,
                info.enabled,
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
            let info = require_input(ctx, &pid)?;
            let mut pool = RfbSessionPool::new();
            pool.with_session(&pid, &info.socket, info.enabled, "scroll", |rfb| {
                rfb.scroll(x, y, dx, dy)
            })?;
        }
        CtlCmd::Type {
            id,
            text,
            via_clipboard,
            delay_ms,
        } => {
            let pid = ProfileId::try_from(id.as_str())?;
            let info = require_input(ctx, &pid)?;
            check_text(&text)?;
            if text_uses_clipboard(&text, via_clipboard) && info.enabled && !read_state(&info.socket).paused {
                stop_clipboard_holder(&info.socket);
            }
            let mut pool = RfbSessionPool::new();
            pool.with_session(&pid, &info.socket, info.enabled, "type", |rfb| {
                rfb.type_text(&text, via_clipboard, delay_ms)
            })?;
        }
        CtlCmd::Key { id, key } => {
            let pid = ProfileId::try_from(id.as_str())?;
            let info = require_input(ctx, &pid)?;
            check_key(&key)?;
            let mut pool = RfbSessionPool::new();
            pool.with_session(&pid, &info.socket, info.enabled, "key", |rfb| rfb.press_key(&key))?;
        }
        CtlCmd::ClipboardSet { id, text } => {
            let pid = ProfileId::try_from(id.as_str())?;
            let info = require_input(ctx, &pid)?;
            check_text(&text)?;
            ensure_allowed_and_record(&pid, &info.socket, info.enabled, "clipboard_set")?;
            spawn_clipboard_holder(&info.socket, &text)?;
        }
        CtlCmd::ClipboardHold { socket } => run_holder(&socket)?,
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Runs {
    Stopped,
    Machine,
    Browser { limited: bool, dialog: bool },
}

#[derive(Debug)]
struct BrowserInspect {
    enabled: bool,
    runs: Runs,
    socket: PathBuf,
}

impl BrowserInspect {
    const fn vm_running(&self) -> bool {
        !matches!(self.runs, Runs::Stopped)
    }

    const fn browser_running(&self) -> bool {
        matches!(self.runs, Runs::Browser { .. })
    }

    const fn limited(&self) -> bool {
        matches!(self.runs, Runs::Browser { limited: true, .. })
    }

    const fn dialog(&self) -> bool {
        matches!(self.runs, Runs::Browser { dialog: true, .. })
    }
}

fn status_json(ctx: &Ctx, id: &ProfileId) -> Result<serde_json::Value> {
    let info = inspect(ctx, id)?;
    let st = read_state(&info.socket).into_status(info.enabled);
    Ok(json!({
        "id": id.as_str(),
        "running": info.vm_running(),
        "browser_running": info.browser_running(),
        "limited": info.limited(),
        "dialog": info.dialog(),
        "agent_control": st.enabled,
        "paused": st.paused,
        "active": st.active,
        "last_action_at_ms": st.last_action_at_ms,
        "last_action": st.last_action,
    }))
}

fn inspect(ctx: &Ctx, id: &ProfileId) -> Result<BrowserInspect> {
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
    let runs = match st {
        RuntimeStatus::Running {
            browser: Some(BrowserStatus::Running { limited, dialog, .. }),
            ..
        } => Runs::Browser { limited, dialog },
        RuntimeStatus::Running { .. } => Runs::Machine,
        RuntimeStatus::Stopped { .. } => Runs::Stopped,
    };
    Ok(BrowserInspect {
        enabled,
        runs,
        socket: ctx.runtime.view_socket(id),
    })
}

fn check_running(id: &ProfileId, info: &BrowserInspect) -> Result<()> {
    if !info.vm_running() {
        bail!("profile '{id}' is stopped");
    }
    if !info.browser_running() {
        bail!("browser is not running in profile '{id}'");
    }
    check_limited(id, info.limited())
}

fn require_running(ctx: &Ctx, id: &ProfileId) -> Result<BrowserInspect> {
    let info = inspect(ctx, id)?;
    check_running(id, &info)?;
    let _ = ctx.runtime.browser_viewer(id, true);
    Ok(info)
}

fn require_input(ctx: &Ctx, id: &ProfileId) -> Result<BrowserInspect> {
    let info = inspect(ctx, id)?;
    check_running(id, &info)?;
    check_no_dialog(id, info.dialog())?;
    let _ = ctx.runtime.browser_viewer(id, true);
    Ok(info)
}

#[cfg(test)]
#[path = "browser_ctl_tests.rs"]
mod tests;
