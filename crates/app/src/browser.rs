//! The profile's browser (ADR 0009, 0013): opened in its running machine with the
//! device the profile keeps for it, a page shown in it, closed; its settings
//! changed (`browser_settings`) and its data worked on (`browser_data`). A
//! profile has it once it is installed (`browser_install`, ADR 0018), from an
//! image that carries its layer.

use anclav_domain::{
    BrowserFault, BrowserPage, BrowserPersona, BrowserTabs, BrowserUrl, Component, Components, ExitAddress,
    FileAnswer, FileAsk, FontSystem, Geometry, Profile, ProfileId, PublicExit, TAB_SLEEPER_REL_DIR,
    TAB_SLEEPER_USER_CHROME_PREF,
};
use rand::Rng;

use crate::error::{AppError, StepExt};
use crate::machines::bootable_image;
use crate::ports::{
    BaseImage, ImageCatalog, MachinePhase, MachineRuntime, MachineState, ProfileStore, RuntimeStatus,
};
use crate::stored::{Locked, load, update};

const KEEP_WINDOW_ON_LAST_TAB_PREF: &str = "user_pref(\"browser.tabs.closeWindowWithLastTab\", false);\n";

/// What the machine is asked to do with its browser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrowserRequest {
    /// Start it (if it is not running) with `config`, its device as the browser
    /// reads it, and `prefs` (`user.js` lines), on a screen of `screen`; show
    /// `url` in it either way. `fonts`: the system whose fonts it reads (none:
    /// Linux's); `font_disk`: the person's fonts of it are attached (ADR 0013).
    Open {
        config: String,
        prefs: String,
        screen: (u16, u16),
        url: Option<BrowserPage>,
        fonts: Option<FontSystem>,
        font_disk: bool,
        /// Whether the profile's exit carries UDP (WireGuard = true; stream exits = false).
        udp: bool,
        /// Inactive background tab discard timeout in minutes (`0` = disabled, ADR 0033).
        tab_discard_minutes: u32,
        /// An agent on this computer may drive it: it starts limited (ADR 0031).
        agent_control: bool,
    },
    Close,
}

/// How the machine's browser stands, as it last said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrowserStatus {
    /// `opened`: how many pages programs in the machine asked for since boot.
    /// `run`: distinguishes starts; `limited`: agent-control limits (ADR 0031);
    /// `dialog`: modal dialog open; `tabs`: open-tabs change counter.
    Running {
        opened: u32,
        run: u32,
        limited: bool,
        dialog: bool,
        tabs: u32,
    },
    /// `closed_unused`: the machine closed it (ADR 0033), not the person,
    /// after nothing used it for this long.
    Stopped {
        closed_unused: Option<std::time::Duration>,
    },
    /// `error`: the machine's words, the log's and «Copy details»' only;
    /// `why`: as a code.
    Failed { error: String, why: BrowserFault },
    /// A program in the machine asked for `url` while the browser was closed.
    Wanted { url: BrowserUrl, opened: u32 },
}

impl BrowserStatus {
    /// How many pages programs in the machine asked for since it booted.
    pub const fn opened(&self) -> u32 {
        match self {
            Self::Running { opened, .. } | Self::Wanted { opened, .. } => *opened,
            Self::Stopped { .. } | Self::Failed { .. } => 0,
        }
    }
}

/// Whether a profile can open a page in its own browser right now, or why not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserCap {
    /// Ready to open in the profile browser (starts the machine if stopped).
    Ready,
    /// Browser is enabled on the profile, but the running machine booted without it.
    NeedsRestart,
    /// Image carries the browser layer, but the profile does not have it enabled.
    NotInstalled,
    /// The running or bootable image has no browser layer.
    NoLayer,
    /// Reserved for remote server profiles when no browser path is available.
    OnServer,
}

fn direct_host_cap(profile: &Profile, status: &RuntimeStatus) -> BrowserCap {
    if !profile.has_browser() {
        return BrowserCap::NotInstalled;
    }
    if matches!(
        status,
        RuntimeStatus::Running {
            browser: Some(BrowserStatus::Failed {
                why: BrowserFault::NotInstalled,
                ..
            }),
            ..
        }
    ) {
        return BrowserCap::NoLayer;
    }
    BrowserCap::Ready
}

/// Pure capability rule shared by [`BrowserService::check`] and the desktop UI.
pub fn browser_cap(
    profile: &Profile,
    running: bool,
    booted_components: Option<&Components>,
    has_layer: bool,
) -> BrowserCap {
    if profile.is_direct_host() {
        return if profile.has_browser() {
            BrowserCap::Ready
        } else {
            BrowserCap::NotInstalled
        };
    }
    if !has_layer {
        return BrowserCap::NoLayer;
    }
    if !profile.has_browser() {
        return BrowserCap::NotInstalled;
    }
    // A machine that started before components existed had the browser.
    if running && booted_components.is_some_and(|c| !c.has(Component::Browser)) {
        return BrowserCap::NeedsRestart;
    }
    BrowserCap::Ready
}

#[derive(Debug)]
pub struct BrowserService<'a, S, R, I> {
    pub(crate) store: &'a S,
    pub(crate) runtime: &'a R,
    pub(crate) images: &'a I,
    tab_discard_minutes: u32,
}

impl<'a, S: ProfileStore, R: MachineRuntime, I: ImageCatalog> BrowserService<'a, S, R, I> {
    pub fn new(store: &'a S, runtime: &'a R, images: &'a I) -> Self {
        Self {
            store,
            runtime,
            images,
            tab_discard_minutes: 0,
        }
    }

    /// Configures inactive background tab discarding in minutes (`0` disables it).
    #[must_use]
    pub const fn with_tab_discard_minutes(mut self, minutes: u32) -> Self {
        self.tab_discard_minutes = minutes;
        self
    }

    /// Whether the profile's machine has the browser: the profile has it on
    /// (ADR 0018); a running machine started with it, from an image that carries
    /// its layer; a stopped one gets it from the image its next start boots (ADR
    /// 0012), refused as that start refuses it.
    pub fn check(&self, id: &ProfileId) -> Result<(), AppError> {
        let profile = load(self.store, id)?;
        let status = self.runtime.status(id).step("read the machine's state")?;
        let cap = if profile.is_direct_host() {
            direct_host_cap(&profile, &status)
        } else {
            let booted = matches!(status, RuntimeStatus::Running { .. })
                .then(|| self.store.state(id).step("load machine state"))
                .transpose()?;
            let image = match booted.as_ref().and_then(|s| s.image.as_deref()) {
                Some(image) => self.images.get(image).step("find the machine's image")?,
                None => bootable_image(self.images, self.runtime)?,
            };
            browser_cap(
                &profile,
                booted.is_some(),
                booted.as_ref().and_then(|s| s.components.as_ref()),
                image.browser_layer.is_some(),
            )
        };
        match cap {
            BrowserCap::Ready => Ok(()),
            BrowserCap::OnServer => Err(AppError::OnServer(id.clone())),
            BrowserCap::NoLayer => Err(AppError::NoBrowser(id.clone())),
            BrowserCap::NotInstalled => Err(AppError::BrowserNotInstalled(id.clone())),
            BrowserCap::NeedsRestart => Err(AppError::BrowserAfterRestart(id.clone())),
        }
    }

    /// Best-effort browser capability for UI views, using the exact same rules as [`Self::check`].
    pub fn capability(&self, profile: &Profile, status: &RuntimeStatus) -> BrowserCap {
        let current = self.images.current().ok().flatten();
        self.capability_with(profile, status, None, current.as_ref())
    }

    /// Like [`Self::capability`], reusing a preloaded machine state and current
    /// image across a batch of profiles without re-reading `state.json` or `images/current`.
    pub fn capability_with(
        &self,
        profile: &Profile,
        status: &RuntimeStatus,
        booted: Option<&MachineState>,
        current_image: Option<&BaseImage>,
    ) -> BrowserCap {
        if profile.is_direct_host() {
            return direct_host_cap(profile, status);
        }
        let running = matches!(status, RuntimeStatus::Running { .. });
        let loaded_state;
        let booted = if running {
            if let Some(s) = booted {
                Some(s)
            } else {
                loaded_state = self.store.state(&profile.id).ok();
                loaded_state.as_ref()
            }
        } else {
            None
        };
        let has_layer = match booted.and_then(|s| s.image.as_deref()) {
            Some(image) if current_image.is_some_and(|c| c.id == image) => {
                current_image.is_some_and(|c| c.browser_layer.is_some())
            }
            Some(image) => self
                .images
                .get(image)
                .ok()
                .is_some_and(|i| i.browser_layer.is_some()),
            None => current_image
                .filter(|c| c.fits(self.runtime.guest_protocol()))
                .is_some_and(|i| i.browser_layer.is_some()),
        };
        browser_cap(
            profile,
            running,
            booted.and_then(|s| s.components.as_ref()),
            has_layer,
        )
    }

    /// Opens the profile's browser, with `url` if given, persisting the drawn
    /// persona once on the profile and recording the active persona on start.
    pub fn open(
        &self,
        id: &ProfileId,
        url: Option<BrowserPage>,
        rng: &mut impl Rng,
    ) -> Result<Geometry, AppError> {
        self.check(id)?;
        let starts = !self.ready(id)?;
        let (profile, persona) = self.persona(id, rng)?;
        let exit = self.exit_address_for(id, &profile.exit);
        let mut resolved = persona.resolve(&profile.device, &profile.resources, exit.as_ref());
        let mut prefs = resolved.user_js();
        prefs.push_str(KEEP_WINDOW_ON_LAST_TAB_PREF);
        if self.tab_discard_minutes > 0 {
            let home = self.guest_home(id, &profile);
            resolved.push_addon_dir(format!("{home}/{TAB_SLEEPER_REL_DIR}"));
            prefs.push_str(TAB_SLEEPER_USER_CHROME_PREF);
        }
        // The person's fonts are read only when a local machine started with
        // those of the system claimed now (host fonts never leave this computer
        // for a remote server, ADR 0019).
        let fonts = persona.os().fonts();
        let booted = self.store.state(id).step("load machine state")?.fonts;
        let geometry = persona.geometry();
        let request = BrowserRequest::Open {
            prefs,
            config: resolved.config_json(),
            screen: geometry.outer,
            url,
            fonts,
            font_disk: profile.location.is_local() && fonts.is_some() && booted == fonts,
            udp: profile.exit.supports_udp(),
            tab_discard_minutes: self.tab_discard_minutes,
            agent_control: persona.agent_control(),
        };
        self.asked(id, &request, "open the browser")?;
        let shown = if starts {
            let locked = Locked::take(self.store, id)?;
            let mut state = self.store.state(id).step("load machine state")?;
            state.browser = Some(persona.clone());
            self.store.set_state(id, &state).step("save machine state")?;
            drop(locked);
            persona
        } else {
            let started = self.store.state(id).step("load machine state")?.browser;
            started.unwrap_or(persona)
        };
        Ok(shown.geometry())
    }

    /// Where the profile's browser window is on its screen: the app's window
    /// shows that window and keeps its shape.
    pub fn geometry(&self, id: &ProfileId, rng: &mut impl Rng) -> Result<Geometry, AppError> {
        Ok(self.persona(id, rng)?.1.geometry())
    }

    /// The profile with its browser's device. A profile from before the browser
    /// gets one drawn now, once, saved under the profile's lock.
    pub fn persona(&self, id: &ProfileId, rng: &mut impl Rng) -> Result<(Profile, BrowserPersona), AppError> {
        update(self.store, id, |profile| {
            Ok(profile
                .browser
                .get_or_insert_with(|| BrowserPersona::generate(rng))
                .clone())
        })
    }

    /// Passes `request` to the machine. One that stopped meanwhile says so, as
    /// the machine's state, not as the socket's failure.
    fn asked(&self, id: &ProfileId, request: &BrowserRequest, step: &'static str) -> Result<(), AppError> {
        self.runtime.browser(id, request).step(step).or_else(|e| {
            self.ready(id)?;
            Err(e)
        })
    }

    pub fn close(&self, id: &ProfileId) -> Result<(), AppError> {
        self.ready(id)?;
        self.asked(id, &BrowserRequest::Close, "close the browser")
    }

    /// Closes an open browser cleanly and waits until it settles as stopped.
    pub fn close_settled(&self, id: &ProfileId) -> Result<(), AppError> {
        use crate::browser_data::{BROWSER_DATA_CLOSE_POLL, BROWSER_DATA_CLOSE_TIMEOUT};
        if self.ready(id)? {
            self.close_and_wait(id, BROWSER_DATA_CLOSE_TIMEOUT, BROWSER_DATA_CLOSE_POLL)?;
        }
        Ok(())
    }

    /// The browser's open tabs as its machine last told them: none while it
    /// is closed, on a machine that is not ready, or on one too old to tell.
    pub fn tabs(&self, id: &ProfileId) -> Result<BrowserTabs, AppError> {
        match self.runtime.status(id).step("read the machine's state")? {
            RuntimeStatus::Running {
                outdated: false,
                phase: MachinePhase::Ready,
                browser: Some(BrowserStatus::Running { tabs: 1.., .. }),
                ..
            } => self.runtime.browser_tabs(id).step("read the browser's tabs"),
            _ => Ok(BrowserTabs::default()),
        }
    }

    /// Best-effort exit address for a running machine with a configured exit.
    pub(crate) fn exit_address_for(&self, id: &ProfileId, exit: &PublicExit) -> Option<ExitAddress> {
        if matches!(exit, PublicExit::None) {
            return None;
        }
        self.runtime.exit_address(id, false).ok().flatten()
    }

    fn guest_home(&self, id: &ProfileId, profile: &Profile) -> String {
        if profile.is_direct_host()
            && let Ok(Ok(FileAnswer::Home { path })) = self.runtime.files(id, FileAsk::Home)
        {
            return path.as_str().trim_end_matches('/').to_owned();
        }
        profile.device.user.home()
    }

    /// The machine runs and is ready; whether its browser runs too.
    pub(crate) fn ready(&self, id: &ProfileId) -> Result<bool, AppError> {
        match self.runtime.status(id).step("read the machine's state")? {
            RuntimeStatus::Running { outdated: true, .. } => Err(AppError::MachineOutdated(id.clone())),
            RuntimeStatus::Running {
                phase: MachinePhase::Ready,
                browser,
                ..
            } => Ok(matches!(browser, Some(BrowserStatus::Running { .. }))),
            _ => Err(AppError::NotRunning(id.clone())),
        }
    }
}

#[cfg(test)]
#[path = "browser_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "browser_tabs_tests.rs"]
mod tabs_tests;

#[cfg(test)]
#[path = "browser_direct_tests.rs"]
mod direct_tests;
