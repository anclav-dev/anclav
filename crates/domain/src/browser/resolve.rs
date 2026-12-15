//! From the persona and the machine to what the browser is started with
//! (ADR 0013): Camoufox's `CAMOU_CONFIG`, the preferences written before the
//! start, and what of it is impossible (a block: refused, and «Auto» is used in
//! its place) or unusual (a warning). One pure step; a value is always derived
//! from one source, never set apart from the others it goes with.

use std::fmt::Write as _;

use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::device::Device;
use crate::exit_address::ExitAddress;
use crate::resources::Resources;

use super::addons::{BROWSER_ADDONS_DIR, BUNDLED_UBLOCK_DIR};
use super::persona::BrowserPersona;
use super::settings::{BrowserOs, BrowserTheme, Media, Noise, Setting};
use super::tables::{System, system};

/// Linux's colour depth (Windows' and macOS' are in their tables).
const COLOR_DEPTH: u8 = 24;
/// Core counts machines commonly have; others are rarer.
pub(super) const COMMON_CORES: [u8; 7] = [2, 4, 6, 8, 10, 12, 16];

/// Which row of the settings a finding belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BrowserSetting {
    System,
    WebGl,
    Fonts,
    Voices,
    Cores,
    Languages,
    Geolocation,
    WebRtc,
    Canvas,
    Audio,
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    /// Refused: the value is not saved, and a start uses «Auto» in its place.
    Block,
    /// Shown on the row; the value is used.
    Warn,
}

/// A broken rule, once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "code", rename_all = "camelCase")]
pub enum Finding {
    /// The browser claims Windows or macOS on a Linux machine: what it draws
    /// with WebGL is software's own pixels, and on Windows (an x86 claim) the
    /// CPU's results may differ from an x86 machine's.
    ClaimedSystem { os: BrowserOs },
    /// A choice of another system than the one claimed («Auto» is used).
    OtherSystem,
    /// More cores than the machine has: a timing test counts the real ones.
    CoresAboveMachine { machine: u8 },
    /// A count few machines have.
    CoresUncommon { cores: u8 },
    /// The languages name no region of the time zone's country.
    LanguageZone { zone: String, country: String },
    /// The position is in another country than the time zone.
    GeoZone { zone: String, country: String },
    /// A browser without WebRTC is rare.
    WebRtcOff,
    /// Off: every profile shows the same.
    NoiseOff,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BrowserFinding {
    pub setting: BrowserSetting,
    pub level: Level,
    #[serde(flatten)]
    pub finding: Finding,
}

/// What the browser starts with, and what is wrong with it.
#[derive(Debug, Clone, PartialEq)]
pub struct Resolution {
    /// `CAMOU_CONFIG`.
    pub config: Map<String, Value>,
    /// Firefox preferences, written to `user.js` before the start.
    pub prefs: Vec<(&'static str, Value)>,
    pub findings: Vec<BrowserFinding>,
}

impl Resolution {
    /// `CAMOU_CONFIG` as the browser reads it.
    pub fn config_json(&self) -> String {
        Value::Object(self.config.clone()).to_string()
    }

    /// Appends `dir` to `CAMOU_CONFIG["addons"]` if not already present.
    pub fn push_addon_dir(&mut self, dir: String) {
        let entry = self
            .config
            .entry("addons")
            .or_insert_with(|| Value::Array(Vec::new()));
        if let Value::Array(list) = entry
            && !list.iter().any(|v| v.as_str() == Some(dir.as_str()))
        {
            list.push(Value::String(dir));
        }
    }

    /// The preferences as `user.js` lines.
    pub fn user_js(&self) -> String {
        self.prefs.iter().fold(String::new(), |mut out, (name, value)| {
            let _ = writeln!(out, "user_pref(\"{name}\", {value});");
            out
        })
    }

    pub fn blocks(&self) -> impl Iterator<Item = &BrowserFinding> {
        self.findings.iter().filter(|f| f.level == Level::Block)
    }
}

impl BrowserPersona {
    /// The browser's configuration on the machine of `device`, `resources` and
    /// its running exit address (when known).
    pub fn resolve(&self, device: &Device, resources: &Resources, exit: Option<&ExitAddress>) -> Resolution {
        let mut r = Resolution {
            config: Map::new(),
            prefs: Vec::new(),
            findings: Vec::new(),
        };
        let table = system(self.os());
        self.screen_keys(table, &mut r.config);
        self.system(&mut r);
        self.place(device, exit, &mut r);
        self.hardware(resources, table, &mut r);
        self.fingerprint(&mut r);
        self.resolve_webrtc(exit, &mut r);
        self.session(&mut r);
        self.addons_config(device, &mut r);
        self.look(&mut r);
        r
    }

    /// The screen, its free area, and the window origin (`geometry`, on the
    /// claimed system's desktop), its colour depth and pixel ratio. Window
    /// outer/inner dimensions are left unpinned so Firefox reports its genuine
    /// live resized size inside the `Xvnc` desktop (clamped `<= avail`), keeping
    /// `inner <= outer <= avail <= screen` and `screenX + outer <= screen`.
    fn screen_keys(&self, table: Option<&System>, c: &mut Map<String, Value>) {
        let g = self.geometry();
        let depth = u16::from(table.map_or(COLOR_DEPTH, |t| t.color_depth));
        for (k, v) in [
            ("screen.width", g.screen.0),
            ("screen.height", g.screen.1),
            ("screen.availWidth", g.avail.0),
            ("screen.availHeight", g.avail.1),
            ("screen.availLeft", g.avail_at.0),
            ("screen.availTop", g.avail_at.1),
            ("screen.colorDepth", depth),
            ("screen.pixelDepth", depth),
            ("window.screenX", g.avail_at.0),
            ("window.screenY", g.avail_at.1),
        ] {
            c.insert(k.to_owned(), json!(v));
        }
        // A whole ratio as a whole number, as Firefox gives it (`1`, `2`).
        let ratio = self.pixel_ratio();
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a whole ratio between 1 and 3"
        )]
        let ratio = if ratio.fract().abs() < f64::EPSILON {
            json!(ratio as u8)
        } else {
            json!(ratio)
        };
        c.insert("window.devicePixelRatio".into(), ratio);
    }

    /// Cores, fonts, media devices, voices, WebGL.
    fn hardware(&self, machine: &Resources, table: Option<&System>, r: &mut Resolution) {
        let cores = match self.cores() {
            Setting::Custom(n) if *n > machine.cores => {
                r.findings.push(BrowserFinding {
                    setting: BrowserSetting::Cores,
                    level: Level::Block,
                    finding: Finding::CoresAboveMachine {
                        machine: machine.cores,
                    },
                });
                machine.cores
            }
            Setting::Custom(n) => *n,
            Setting::Auto => machine.cores,
        };
        if !COMMON_CORES.contains(&cores) {
            r.findings
                .push(warn(BrowserSetting::Cores, Finding::CoresUncommon { cores }));
        }
        r.config
            .insert("navigator.hardwareConcurrency".into(), json!(cores));
        let os = self.os();
        if self.fonts().custom().is_some_and(|g| !g.fit(os)) {
            r.findings
                .push(block(BrowserSetting::Fonts, Finding::OtherSystem));
        }
        r.config.insert("fonts".into(), json!(self.font_list()));
        let media = self.media().custom().copied().unwrap_or(Media::AUTO);
        r.config.extend(self.media_keys(media));
        self.voice_keys(table, r);
        self.webgl_keys(table, r);
        // Never allow regional DoH to bypass the VM's exit-routed DNS resolver.
        r.prefs.push(("network.trr.mode", json!(5)));
        // On 3+ GiB VMs, relax SpiderMonkey heap watermark & Fission webIsolated
        // count above the minimal guest-agent floor so heavy anti-bot WASM runs smoothly.
        if machine.memory_mib >= 3072 {
            r.prefs
                .push(("javascript.options.mem.high_water_mark", json!(256)));
            r.prefs.push(("dom.ipc.processCount.webIsolated", json!(2)));
        }
    }

    /// Noise and Do Not Track. Clean `Noise::OFF` (default) emits no warning on
    /// any OS because injected canvas/audio/text noise triggers lie-detection on
    /// Cloudflare/Arkose; partial noise states still warn.
    fn fingerprint(&self, r: &mut Resolution) {
        let seed = self.seed();
        let noise = self.noise();
        let clean_no_noise = noise == Noise::OFF;
        for (on, key, value, setting) in [
            (
                noise.canvas,
                "canvas:seed",
                seed % (1 << 31),
                BrowserSetting::Canvas,
            ),
            (
                noise.audio,
                "audio:seed",
                (seed >> 16) % (1 << 31),
                BrowserSetting::Audio,
            ),
            (
                noise.text,
                "fonts:spacing_seed",
                (seed >> 32) % (1 << 31),
                BrowserSetting::Text,
            ),
        ] {
            if on {
                r.config.insert(key.into(), json!(value));
            } else if !clean_no_noise {
                r.findings.push(warn(setting, Finding::NoiseOff));
            }
        }
        // The header and the page's value both come from the preference.
        r.prefs
            .push(("privacy.donottrackheader.enabled", json!(self.dnt())));
        r.prefs
            .push(("privacy.globalprivacycontrol.enabled", json!(self.dnt())));
    }

    /// Enabled extension directories for Camoufox's `CAMOU_CONFIG["addons"]`:
    /// bundled uBlock Origin only when enabled, plus each enabled user addon.
    fn addons_config(&self, device: &Device, r: &mut Resolution) {
        let mut dirs = Vec::new();
        if self.ublock_enabled() {
            dirs.push(BUNDLED_UBLOCK_DIR.to_owned());
        }
        for addon in self.addons() {
            if addon.enabled {
                dirs.push(format!(
                    "/home/{}/{BROWSER_ADDONS_DIR}/{}",
                    device.user.as_str(),
                    addon.id.as_str()
                ));
            }
        }
        r.config.insert("addons".into(), json!(dirs));
    }

    fn session(&self, r: &mut Resolution) {
        let pages = self.start_pages();
        if !pages.is_empty() {
            let joined: Vec<&str> = pages.iter().map(super::BrowserUrl::as_str).collect();
            r.prefs
                .push(("browser.startup.homepage", json!(joined.join("|"))));
        }
        // 3: the last session; 1: the start pages; 0: a blank page.
        let page = match (self.restore_session(), pages.is_empty()) {
            (true, _) => 3,
            (false, false) => 1,
            (false, true) => 0,
        };
        r.prefs.push(("browser.startup.page", json!(page)));
        r.prefs.push((
            "privacy.clearOnShutdown.openWindows",
            json!(!self.restore_session()),
        ));
    }

    /// The browser's own frame and what pages are told (`prefers-color-scheme`:
    /// 0 dark, 1 light), both the same way. The frame is Firefox's own theme,
    /// which follows the system's colours: they are given as dark or light. (A
    /// built-in dark or light theme instead is chosen once, in the profile's
    /// add-on list, and a later choice would not take.) Its height is the
    /// geometry's density.
    fn look(&self, r: &mut Resolution) {
        let density = self.geometry().density.pref();
        r.prefs.push(("browser.uidensity", json!(density)));
        let (scheme, dark) = match self.theme() {
            BrowserTheme::Dark => (0, 1),
            BrowserTheme::Light => (1, 0),
        };
        r.prefs.push(("ui.systemUsesDarkTheme", json!(dark)));
        r.prefs
            .push(("layout.css.prefers-color-scheme.content-override", json!(scheme)));
    }
}

pub(super) const fn warn(setting: BrowserSetting, finding: Finding) -> BrowserFinding {
    BrowserFinding {
        setting,
        level: Level::Warn,
        finding,
    }
}

pub(super) const fn block(setting: BrowserSetting, finding: Finding) -> BrowserFinding {
    BrowserFinding {
        setting,
        level: Level::Block,
        finding,
    }
}

#[cfg(test)]
#[path = "resolve_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "resolve_exit_tests.rs"]
mod exit_tests;
