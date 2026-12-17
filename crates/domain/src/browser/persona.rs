//! The device the profile's browser shows (ADR 0009, 0013): drawn once per
//! profile and kept, so every start looks the same. The screen and the seed are
//! drawn; every other setting is «Auto» until the person chooses, and «Auto»
//! follows the machine. A persona stored before the settings reads as all «Auto».

use rand::Rng;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::names::Timezone;

use super::BrowserUrl;
use super::addons::{ADDONS_MAX, BrowserAddon};
use super::settings::{
    BrowserOs, BrowserTheme, FontGroups, GeoPoint, Languages, Media, Noise, NoisePreset, Setting,
    SettingError, Voices, WebGlPair, WebRtc,
};
use super::tables::system;

#[derive(Debug, Error, PartialEq, Eq)]
#[error("a browser screen must be one of the common sizes of its system: {list}", list = screens_of(*.0).iter().map(|(w, h, _)| format!("{w}x{h}")).collect::<Vec<_>>().join(", "))]
pub struct ScreenError(pub BrowserOs);

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PersonaError {
    #[error(transparent)]
    Screen(#[from] ScreenError),
    #[error(transparent)]
    Setting(#[from] SettingError),
    /// The persona was made by a newer anclav: this one cannot show the same device.
    #[error("the browser's device was made by a newer anclav (resolver {0}): update anclav")]
    Resolver(u32),
}

/// What «Auto» resolves to is this build's resolver's, numbered. A persona
/// keeps the number it was made with, so an update that changes what «Auto»
/// gives (a new table, another draw, another salt) takes a new number and
/// keeps the older ones' results for the personas that have them: sites that
/// remember a profile never see its device change because the app was updated.
/// «New fingerprint» takes the current one. One stored before numbers reads as
/// 1: the results it has shown since.
pub const PERSONA_RESOLVER: u32 = 1;

/// Screens common on Linux desktops and laptops, most common first; the first is
/// drawn most often. Linux shows them at a ratio of 1.
pub const SCREENS: [(u16, u16); 6] = [
    (1920, 1080),
    (1366, 768),
    (1536, 864),
    (1440, 900),
    (1600, 900),
    (2560, 1440),
];

/// One of `os`'s screens: its most common half the time, the others in turn
/// otherwise.
pub(super) fn drawn_screen(os: BrowserOs, rng: &mut impl Rng) -> (u16, u16) {
    let screens = screens_of(os);
    let at = if rng.random_bool(0.5) {
        0
    } else {
        rng.random_range(1..screens.len())
    };
    (screens[at].0, screens[at].1)
}

/// The screens a browser on `os` may show, most common first, each with its
/// pixel ratio: Linux's [`SCREENS`] at 1; Windows' and macOS' as recorded.
pub fn screens_of(os: BrowserOs) -> Vec<(u16, u16, f64)> {
    system(os).map_or_else(
        || SCREENS.iter().map(|&(w, h)| (w, h, 1.0)).collect(),
        |s| s.screens.iter().map(|x| (x.0, x.1, x.2)).collect(),
    )
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawPersona")]
#[allow(clippy::struct_excessive_bools, reason = "independent browser settings")]
pub struct BrowserPersona {
    /// The resolver «Auto» is resolved by ([`PERSONA_RESOLVER`]).
    pub(super) resolver: u32,
    pub(super) width: u16,
    pub(super) height: u16,
    /// What the browser says it runs on; «Auto» is Linux, the machine's own.
    pub(super) os: Setting<BrowserOs>,
    /// Feeds the persona's own variations (canvas, audio, text metrics) and its
    /// draws (fonts, device names, the window): stable for the profile,
    /// different between profiles, changed only by «New fingerprint».
    pub(super) seed: u64,
    pub(super) languages: Setting<Languages>,
    pub(super) timezone: Setting<Timezone>,
    pub(super) geolocation: Setting<GeoPoint>,
    /// When `geolocation` is Auto and the exit country is known, derive jittered
    /// zone coordinates with Ask permission (default on).
    pub(super) auto_geo: bool,
    pub(super) webrtc: WebRtc,
    pub(super) noise: Noise,
    pub(super) webgl: Setting<WebGlPair>,
    pub(super) fonts: Setting<FontGroups>,
    pub(super) cores: Setting<u8>,
    pub(super) media: Setting<Media>,
    pub(super) voices: Setting<Voices>,
    /// Do Not Track and Global Privacy Control, together.
    pub(super) dnt: bool,
    pub(super) start_pages: Vec<BrowserUrl>,
    /// The tabs and windows open when it closed come back at its start.
    pub(super) restore_session: bool,
    pub(super) theme: BrowserTheme,
    /// Whether the bundled uBlock Origin extension is loaded (default off to
    /// avoid breaking OAuth sign-ins or site scripts unless desired).
    pub(super) ublock_enabled: bool,
    /// Strict per-profile opt-in allowing host MCP agents to inspect screenshots
    /// and send native RFB/X11 input to this profile's browser (ADR 0031, default off).
    pub(super) agent_control: bool,
    /// User-installed extensions unpacked in the guest's addons folder.
    pub(super) addons: Vec<BrowserAddon>,
}

#[derive(Deserialize)]
#[allow(clippy::struct_excessive_bools, reason = "mirrors BrowserPersona fields")]
struct RawPersona {
    #[serde(default = "first_resolver")]
    resolver: u32,
    width: u16,
    height: u16,
    seed: u64,
    #[serde(default)]
    os: Setting<BrowserOs>,
    #[serde(default)]
    languages: Setting<Languages>,
    #[serde(default)]
    timezone: Setting<Timezone>,
    #[serde(default)]
    geolocation: Setting<GeoPoint>,
    #[serde(default = "on")]
    auto_geo: bool,
    #[serde(default)]
    webrtc: WebRtc,
    #[serde(default)]
    noise: Noise,
    #[serde(default)]
    webgl: Setting<WebGlPair>,
    #[serde(default)]
    fonts: Setting<FontGroups>,
    #[serde(default)]
    cores: Setting<u8>,
    #[serde(default)]
    media: Setting<Media>,
    #[serde(default)]
    voices: Setting<Voices>,
    #[serde(default)]
    dnt: bool,
    #[serde(default)]
    start_pages: Vec<BrowserUrl>,
    #[serde(default = "on")]
    restore_session: bool,
    #[serde(default)]
    theme: BrowserTheme,
    #[serde(default)]
    ublock_enabled: bool,
    #[serde(default)]
    agent_control: bool,
    #[serde(default)]
    addons: Vec<BrowserAddon>,
}

const fn on() -> bool {
    true
}

const fn first_resolver() -> u32 {
    1
}

impl TryFrom<RawPersona> for BrowserPersona {
    type Error = PersonaError;
    fn try_from(r: RawPersona) -> Result<Self, PersonaError> {
        if r.resolver == 0 || r.resolver > PERSONA_RESOLVER {
            return Err(PersonaError::Resolver(r.resolver));
        }
        let base = Self::on(
            r.os.custom().copied().unwrap_or_default(),
            (r.width, r.height),
            r.seed,
        )?;
        let mut p = Self {
            resolver: r.resolver,
            os: r.os,
            languages: r.languages,
            timezone: r.timezone,
            geolocation: r.geolocation,
            auto_geo: r.auto_geo,
            webrtc: r.webrtc,
            noise: r.noise,
            webgl: r.webgl,
            fonts: r.fonts,
            media: r.media,
            voices: r.voices,
            dnt: r.dnt,
            restore_session: r.restore_session,
            theme: r.theme,
            ublock_enabled: r.ublock_enabled,
            agent_control: r.agent_control,
            addons: r.addons.into_iter().take(ADDONS_MAX).collect(),
            ..base
        };
        p.apply(BrowserChange::Cores(r.cores))?;
        p.apply(BrowserChange::StartPages(r.start_pages))?;
        Ok(p)
    }
}

/// One setting changed, as the app and `anclav browser-set` ask for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "setting", content = "value", rename_all = "camelCase")]
pub enum BrowserChange {
    /// Another system: the choices of the one before that it has not (a WebGL
    /// pair, font groups, voices) go back to «Auto», and a screen it has not
    /// becomes its most common one.
    Os(Setting<BrowserOs>),
    Screen((u16, u16)),
    Languages(Setting<Languages>),
    Timezone(Setting<Timezone>),
    Geolocation(Setting<GeoPoint>),
    AutoGeo(bool),
    WebRtc(WebRtc),
    NoisePreset(NoisePreset),
    Canvas(bool),
    Audio(bool),
    Text(bool),
    WebGl(Setting<WebGlPair>),
    Fonts(Setting<FontGroups>),
    Cores(Setting<u8>),
    Media(Setting<Media>),
    Voices(Setting<Voices>),
    Dnt(bool),
    StartPages(Vec<BrowserUrl>),
    RestoreSession(bool),
    Theme(BrowserTheme),
    Ublock(bool),
    AgentControl(bool),
}

impl BrowserPersona {
    /// A persona on `screen` with every setting «Auto».
    pub fn new(screen: (u16, u16), seed: u64) -> Result<Self, ScreenError> {
        Self::on(BrowserOs::Linux, screen, seed)
    }

    /// Every setting «Auto» but the system, on one of its screens.
    pub(super) fn on(os: BrowserOs, screen: (u16, u16), seed: u64) -> Result<Self, ScreenError> {
        if !screens_of(os).iter().any(|(w, h, _)| (*w, *h) == screen) {
            return Err(ScreenError(os));
        }
        Ok(Self {
            resolver: PERSONA_RESOLVER,
            width: screen.0,
            height: screen.1,
            os: Setting::Auto,
            seed,
            languages: Setting::Auto,
            timezone: Setting::Auto,
            geolocation: Setting::Auto,
            auto_geo: true,
            webrtc: WebRtc::Auto,
            noise: Noise::default(),
            webgl: Setting::Auto,
            fonts: Setting::Auto,
            cores: Setting::Auto,
            media: Setting::Auto,
            voices: Setting::Auto,
            dnt: false,
            start_pages: Vec::new(),
            restore_session: true,
            theme: BrowserTheme::Dark,
            ublock_enabled: false,
            agent_control: false,
            addons: Vec::new(),
        })
    }

    /// Full HD half the time, the other common sizes in turn otherwise.
    #[allow(clippy::missing_panics_doc, reason = "every common screen is taken")]
    pub fn generate(rng: &mut impl Rng) -> Self {
        #[allow(clippy::unwrap_used, reason = "a screen of the list")]
        Self::new(drawn_screen(BrowserOs::Linux, rng), rng.random()).unwrap()
    }

    /// Another device for the sites («New fingerprint»): delegates to
    /// [`Self::renewed_for`] using the default machine core count.
    #[must_use]
    pub fn renewed(&self, rng: &mut impl Rng) -> Self {
        self.renewed_for(crate::resources::Resources::default().cores, rng)
    }

    /// The resolver this persona's «Auto» is resolved by.
    pub const fn resolver(&self) -> u32 {
        self.resolver
    }
    pub const fn screen(&self) -> (u16, u16) {
        (self.width, self.height)
    }
    /// The screen's pixel ratio, as its system has it.
    pub fn pixel_ratio(&self) -> f64 {
        screens_of(self.os())
            .iter()
            .find(|(w, h, _)| (*w, *h) == self.screen())
            .map_or(1.0, |s| s.2)
    }
    /// The system the browser claims («Auto»: Linux).
    pub fn os(&self) -> BrowserOs {
        self.os.custom().copied().unwrap_or_default()
    }
    pub const fn os_setting(&self) -> &Setting<BrowserOs> {
        &self.os
    }
    pub const fn seed(&self) -> u64 {
        self.seed
    }
    pub const fn languages(&self) -> &Setting<Languages> {
        &self.languages
    }
    pub const fn timezone(&self) -> &Setting<Timezone> {
        &self.timezone
    }
    pub const fn geolocation(&self) -> &Setting<GeoPoint> {
        &self.geolocation
    }
    pub const fn auto_geo(&self) -> bool {
        self.auto_geo
    }
    pub const fn webrtc(&self) -> WebRtc {
        self.webrtc
    }
    pub const fn noise(&self) -> Noise {
        self.noise
    }
    pub const fn webgl(&self) -> &Setting<WebGlPair> {
        &self.webgl
    }
    pub const fn fonts(&self) -> &Setting<FontGroups> {
        &self.fonts
    }
    pub const fn cores(&self) -> &Setting<u8> {
        &self.cores
    }
    pub const fn media(&self) -> &Setting<Media> {
        &self.media
    }
    pub const fn voices(&self) -> &Setting<Voices> {
        &self.voices
    }
    pub const fn dnt(&self) -> bool {
        self.dnt
    }
    pub fn start_pages(&self) -> &[BrowserUrl] {
        &self.start_pages
    }
    pub const fn restore_session(&self) -> bool {
        self.restore_session
    }
    pub const fn theme(&self) -> BrowserTheme {
        self.theme
    }
    pub const fn ublock_enabled(&self) -> bool {
        self.ublock_enabled
    }
    pub const fn agent_control(&self) -> bool {
        self.agent_control
    }
    pub fn addons(&self) -> &[BrowserAddon] {
        &self.addons
    }
}

#[cfg(test)]
#[path = "persona_resolver_tests.rs"]
mod resolver_tests;
