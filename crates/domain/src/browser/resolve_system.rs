//! What a Windows or macOS persona resolves to beyond the screen and devices
//! (ADR 0013): what the browser says of itself, its CPU, what its build does
//! otherwise on that system, and the system's voices.

use serde_json::{Value, json};

use super::persona::BrowserPersona;
use super::resolve::{BrowserSetting, Finding, Resolution, block, warn};
use super::settings::{BrowserOs, Voices};
use super::tables::{
    Draw, LINUX_AMD_GPUS, LINUX_INTEL_GPUS, LINUX_SPEECHD, System, VoicePacks, system as table_of, ua_of,
};
use super::webgl::{CpuMaker, webgl_device};

/// Salt for drawing a Linux hardware Mesa GPU pair from the persona seed.
const LINUX_GPU_SALT: u64 = 0x6c67_7075;

/// What stock Firefox on Windows does that the Linux build does otherwise
/// (Camoufox's `launcher-constants.json`, `windowsBehaviourPrefs`).
const WINDOWS_PREFS: [(&str, Pref); 9] = [
    ("layout.word_select.eat_space_to_next_word", Pref::Bool(true)),
    ("general.autoScroll", Pref::Bool(true)),
    ("middlemouse.paste", Pref::Bool(false)),
    ("middlemouse.scrollbarPosition", Pref::Bool(false)),
    ("full-screen-api.transition-duration.enter", Pref::Text("200 200")),
    ("full-screen-api.transition-duration.leave", Pref::Text("200 200")),
    ("ui.scrollToClick", Pref::Int(0)),
    ("slider.snapMultiplier", Pref::Int(6)),
    (
        "layout.scrollbars.click_and_hold_track.continue_to_end",
        Pref::Bool(false),
    ),
];
/// `general.cpu_identity`: results computed as Intel's x86, AMD's, or ARM64.
const CPU_INTEL: u8 = 1;
const CPU_AMD: u8 = 2;
const CPU_ARM: u8 = 3;
/// macOS overlay scrollbar style (`widget.non-native-theme.scrollbar.style`).
const MACOS_SCROLLBARS: u8 = 1;
/// GTK overlay scrollbar style (`widget.non-native-theme.scrollbar.style`).
const GTK_SCROLLBARS: u8 = 2;
/// Windows 11 thin scrollbar style (`widget.non-native-theme.scrollbar.style`).
const WINDOWS_SCROLLBARS: u8 = 5;
/// Authentic auto-hide overlay scrollbars (`ui.useOverlayScrollbars`) across Linux (GNOME/GTK),
/// Windows 11, and macOS.
const OVERLAY_SCROLLBARS: u8 = 1;
/// Thin scrollbar width in CSS pixels (`widget.non-native-theme.scrollbar.size.override`).
const THIN_SCROLLBAR_PX: u8 = 8;

#[derive(Debug, Clone, Copy)]
enum Pref {
    Bool(bool),
    Int(i32),
    Text(&'static str),
}

impl Pref {
    fn value(self) -> Value {
        match self {
            Self::Bool(b) => json!(b),
            Self::Int(i) => json!(i),
            Self::Text(t) => json!(t),
        }
    }
}

impl BrowserPersona {
    /// What the browser says of itself, from the pinned Firefox's version, and
    /// its CPU, the one its results are computed as: an `x86_64` desktop on Linux
    /// (the common one, as Camoufox says it on any machine) and on Windows
    /// (every recorded Windows machine with a graphics card has an x86 CPU),
    /// Apple silicon on macOS, the machine's own kind; an integrated GPU's
    /// maker where the GPU names one. Windows and macOS also
    /// get what the build does otherwise on that system (Camoufox's launcher
    /// sets the same on a Linux machine), and their warning.
    pub(super) fn system(&self, r: &mut Resolution) {
        let os = self.os();
        let ua = ua_of(os);
        for (k, v) in [
            ("navigator.userAgent", &ua.user_agent),
            ("headers.User-Agent", &ua.user_agent),
            ("navigator.platform", &ua.platform),
            ("navigator.oscpu", &ua.oscpu),
            ("navigator.appVersion", &ua.app_version),
        ] {
            r.config.insert(k.into(), json!(v));
        }
        r.config.insert("navigator.maxTouchPoints".into(), json!(0));
        let implied = self.gpu(table_of(os)).and_then(|(v, r)| {
            webgl_device(v, r).and_then(|d| d.cpu).or(match v {
                "Intel" => Some(CpuMaker::Intel),
                "AMD" => Some(CpuMaker::Amd),
                _ => None,
            })
        });
        let intel = implied.map_or_else(|| self.drawn_intel(), |m| m == CpuMaker::Intel);
        let (arch, maker, identity) = match os {
            BrowserOs::MacOs => ("arm", "apple", CPU_ARM),
            BrowserOs::Linux | BrowserOs::Windows if intel => ("x86", "intel", CPU_INTEL),
            BrowserOs::Linux | BrowserOs::Windows => ("x86", "amd", CPU_AMD),
        };
        r.config.insert("cpu:arch".into(), json!(arch));
        r.config.insert("cpu:manufacturer".into(), json!(maker));
        r.prefs.push(("general.cpu_identity", json!(identity)));
        match os {
            BrowserOs::Linux => {
                r.prefs
                    .push(("ui.useOverlayScrollbars", json!(OVERLAY_SCROLLBARS)));
                r.prefs.push((
                    "widget.non-native-theme.scrollbar.size.override",
                    json!(THIN_SCROLLBAR_PX),
                ));
                r.prefs
                    .push(("widget.non-native-theme.scrollbar.style", json!(GTK_SCROLLBARS)));
                r.prefs
                    .push(("widget.non-native-theme.gtk.scrollbar.round-thumb", json!(true)));
                r.prefs.push((
                    "widget.non-native-theme.gtk.scrollbar.allow-buttons",
                    json!(false),
                ));
                r.prefs
                    .push(("widget.gtk.overlay-scrollbars.enabled", json!(true)));
                return;
            }
            BrowserOs::Windows => {
                // The CRT's last bit of Math.sin…, Windows' keyboard and native non-overlay scrollbars.
                r.prefs.push(("javascript.options.use_ucrt_math", json!(true)));
                r.config.insert("input:windowsKeyboard".into(), json!(true));
                r.prefs.extend(WINDOWS_PREFS.iter().map(|(k, v)| (*k, v.value())));
                r.prefs.push(("ui.useOverlayScrollbars", json!(0)));
                r.prefs.push((
                    "widget.non-native-theme.scrollbar.style",
                    json!(WINDOWS_SCROLLBARS),
                ));
            }
            BrowserOs::MacOs => {
                // A wheel's lines are not doubled on macOS.
                r.prefs
                    .push(("mousewheel.system_scroll_override.enabled", json!(false)));
                r.prefs
                    .push(("ui.useOverlayScrollbars", json!(OVERLAY_SCROLLBARS)));
                r.prefs.push((
                    "widget.non-native-theme.scrollbar.size.override",
                    json!(THIN_SCROLLBAR_PX),
                ));
                r.prefs
                    .push(("widget.non-native-theme.scrollbar.style", json!(MACOS_SCROLLBARS)));
            }
        }
        r.findings
            .push(warn(BrowserSetting::System, Finding::ClaimedSystem { os }));
    }

    /// Speech voices: on Linux none or speech-dispatcher's; on Windows and
    /// macOS the system's own, for the display language resolved before.
    /// Never the computer's, whatever the list.
    pub(super) fn voice_keys(&self, table: Option<&System>, r: &mut Resolution) {
        let speechd = self.voices().custom() == Some(&Voices::SpeechDispatcher);
        match table {
            None if speechd => {
                r.config.insert("voices:speechd".into(), LINUX_SPEECHD.clone());
            }
            None => {
                r.config.insert("voices".into(), json!([]));
            }
            Some(t) => {
                if speechd {
                    r.findings
                        .push(block(BrowserSetting::Voices, Finding::OtherSystem));
                }
                let language = r
                    .config
                    .get("navigator.language")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let voices = json!(voices_for(&t.voices, language));
                r.config.insert("voices".into(), voices);
            }
        }
        r.config.insert("voices:blockIfNotDefined".into(), json!(true));
    }

    /// The WebGL pair: chosen (when the system has it), or drawn from the
    /// system's hardware GPUs (on Linux, a Mesa Intel/AMD pair matching the
    /// persona's CPU maker instead of exposing software `llvmpipe`).
    fn gpu<'a>(&'a self, table: Option<&'a System>) -> Option<(&'a str, &'a str)> {
        let os = self.os();
        let chosen = self.webgl().custom().filter(|pair| pair.of(os));
        chosen.map(|p| (p.vendor(), p.renderer())).or_else(|| {
            if let Some(t) = table {
                self.drawn_gpu(&t.webgl).map(|g| (g.0.as_str(), g.1.as_str()))
            } else {
                let pool = if self.drawn_intel() {
                    LINUX_INTEL_GPUS
                } else {
                    LINUX_AMD_GPUS
                };
                #[allow(clippy::cast_possible_truncation, reason = "small static slice")]
                let idx = (Draw::new(self.seed(), LINUX_GPU_SALT).next() % pool.len() as u64) as usize;
                pool.get(idx).copied()
            }
        })
    }

    /// The WebGL pair and, on Windows and macOS, the limits, extensions and
    /// precisions recorded with it, and WebGL2 only where that device has it.
    /// A pair of another system is refused; Linux's «Auto» writes nothing.
    pub(super) fn webgl_keys(&self, table: Option<&System>, r: &mut Resolution) {
        if self.webgl().custom().is_some_and(|pair| !pair.of(self.os())) {
            r.findings
                .push(block(BrowserSetting::WebGl, Finding::OtherSystem));
        }
        let Some((vendor, renderer)) = self.gpu(table) else {
            return;
        };
        r.config.insert("webGl:vendor".into(), json!(vendor));
        r.config.insert("webGl:renderer".into(), json!(renderer));
        if let Some(device) = webgl_device(vendor, renderer) {
            r.config.extend(device.config.clone());
            r.prefs.push(("webgl.enable-webgl2", json!(device.webgl2)));
        }
    }
}

/// The voices of the display language's pack (`de-DE`, or another of `de`),
/// or the system's fallback.
fn voices_for<'a>(voices: &'a VoicePacks, language: &str) -> &'a [Value] {
    let lang = language.split('-').next().unwrap_or_default();
    voices
        .packs
        .get(language)
        .or_else(|| {
            voices
                .packs
                .iter()
                .find(|(tag, _)| tag.split('-').next() == Some(lang))
                .map(|(_, v)| v)
        })
        .or_else(|| voices.packs.get(&voices.fallback))
        .map_or(&[], Vec::as_slice)
}
