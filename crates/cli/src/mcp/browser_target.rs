//! The profile whose browser an MCP `browser` action is for: whether its agent
//! control is on, whether its machine and browser run, and whether that browser
//! started with an agent's limits (ADR 0031).

use std::path::PathBuf;

use anclav_app::{BrowserStatus, MachineRuntime, ProfileStore, RuntimeStatus};
use anclav_domain::{Profile, ProfileId};
use anclav_vmm_client::agent_browser::RfbSessionPool;
use anyhow::{Result, bail};

use crate::ctx::Ctx;
use crate::mcp::browser_guard::{check_limited, check_no_dialog};
use crate::mcp::browser_lease::renew_browser_viewer;

/// How the profile's machine and its browser run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Runs {
    Stopped,
    Machine,
    /// `limited`: it started with an agent's limits; `dialog`: a dialog
    /// window is open on its screen.
    Browser {
        limited: bool,
        dialog: bool,
    },
}

impl Runs {
    /// A running machine whose browser last said `browser`.
    fn with(browser: Option<&BrowserStatus>) -> Self {
        match browser {
            Some(&BrowserStatus::Running { limited, dialog, .. }) => Self::Browser { limited, dialog },
            _ => Self::Machine,
        }
    }
}

pub(crate) struct Target {
    pub(crate) socket: PathBuf,
    pub(crate) enabled: bool,
    runs: Runs,
}

impl Target {
    pub(crate) fn vm_running(&self) -> bool {
        self.runs != Runs::Stopped
    }

    pub(crate) fn browser_running(&self) -> bool {
        matches!(self.runs, Runs::Browser { .. })
    }

    pub(crate) fn limited(&self) -> bool {
        matches!(self.runs, Runs::Browser { limited: true, .. })
    }

    pub(crate) fn dialog(&self) -> bool {
        matches!(self.runs, Runs::Browser { dialog: true, .. })
    }
}

pub(crate) fn inspect_target(ctx: &Ctx, id: &ProfileId) -> Result<Target> {
    inspect_profile(ctx, &load_profile(ctx, id)?)
}

pub(crate) fn load_profile(ctx: &Ctx, id: &ProfileId) -> Result<Profile> {
    ctx.profiles
        .load(id)
        .map_err(anyhow::Error::from_boxed)?
        .ok_or_else(|| anyhow::anyhow!("profile '{id}' not found"))
}

pub(crate) fn inspect_profile(ctx: &Ctx, profile: &Profile) -> Result<Target> {
    let id = &profile.id;
    let enabled = profile
        .browser
        .as_ref()
        .is_some_and(anclav_domain::BrowserPersona::agent_control);
    if !profile.location.is_local() {
        ctx.prepare_secrets_noninteractive()?;
    }
    let status = ctx
        .runtime
        .status_for(profile)
        .map_err(anyhow::Error::from_boxed)?;
    let runs = match status {
        RuntimeStatus::Running { browser, .. } => Runs::with(browser.as_ref()),
        RuntimeStatus::Stopped { .. } => Runs::Stopped,
    };
    let socket = ctx.runtime.view_socket(id);
    Ok(Target {
        socket,
        enabled,
        runs,
    })
}

pub(crate) fn require_ready(ctx: &Ctx, pool: &mut RfbSessionPool, id: &ProfileId) -> Result<Target> {
    let target = inspect_target(ctx, id)?;
    if !target.enabled {
        pool.drop_profile(id);
        bail!(
            "Agent browser control is disabled for profile '{id}'. Enable it in Profile → Browser → Allow AI agent control."
        );
    }
    if !target.vm_running() {
        pool.drop_profile(id);
        bail!("Profile '{id}' is stopped. Start it before controlling the browser.");
    }
    if !target.browser_running() {
        pool.drop_profile(id);
        bail!("Browser is not running in profile '{id}'. Call browser action 'open' first.");
    }
    if let Err(e) = check_limited(id, target.limited()) {
        pool.drop_profile(id);
        return Err(e);
    }
    renew_browser_viewer(ctx, id);
    Ok(target)
}

/// [`require_ready`], for an action that sends input: none while a dialog
/// window is open on the browser's screen (ADR 0031 § 5).
pub(crate) fn require_input(ctx: &Ctx, pool: &mut RfbSessionPool, id: &ProfileId) -> Result<Target> {
    let target = require_ready(ctx, pool, id)?;
    check_no_dialog(id, target.dialog())?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_open_dialog_on_a_limited_browser_holds_the_agents_input() {
        let id = ProfileId::try_from("work").unwrap();
        let target = |dialog| Target {
            socket: PathBuf::new(),
            enabled: true,
            runs: Runs::with(Some(&BrowserStatus::Running {
                opened: 0,
                run: 1,
                limited: true,
                dialog,
                tabs: 0,
            })),
        };
        let open = target(true);
        assert!(open.limited() && open.dialog());
        assert!(check_no_dialog(&id, open.dialog()).is_err());
        let closed = target(false);
        assert!(closed.limited() && !closed.dialog());
        assert!(check_no_dialog(&id, closed.dialog()).is_ok());
        assert_eq!(Runs::with(None), Runs::Machine);
    }
}
