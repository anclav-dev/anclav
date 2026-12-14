//! What a machine of each system really has, from Camoufox's data at the pinned
//! browser (`scripts/browser-data` writes `data/`): Linux's fonts, sound cards
//! and cameras and speech-dispatcher's voices; Windows' and macOS' user agent,
//! screens, WebGL pairs, fonts, devices and voices; and where each time zone is
//! (the image's `zone.tab`, `image/builder/build-system.sh`). Draws from them
//! are the persona's own: a seeded generator of ours, so a new version of a
//! library never redraws a profile's device.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde::Deserialize;
use serde_json::Value;

use super::settings::BrowserOs;

const FONTS: &str = include_str!("data/linux-fonts.json");
const MEDIA: &str = include_str!("data/linux-media.json");
const VOICES: &str = include_str!("data/linux-voices.json");
const WINDOWS: &str = include_str!("data/windows.json");
const MACOS: &str = include_str!("data/macos.json");
const LINUX_UA_JSON: &str = include_str!("data/linux-ua.json");
/// `<zone> <country> <ISO 6709 place>` per line, sorted by zone.
const ZONE_PLACES: &str = include_str!("../zone-places.txt");

/// Realistic hardware Mesa WebGL vendor/renderer pairs for Intel `x86_64` Linux desktops.
pub const LINUX_INTEL_GPUS: &[(&str, &str)] = &[
    ("Intel", "Mesa Intel(R) Iris(R) Xe Graphics (ADL GT2)"),
    ("Intel", "Mesa Intel(R) UHD Graphics 630 (CFL GT2)"),
    ("Intel", "Mesa Intel(R) UHD Graphics 620 (KBL GT2)"),
];

/// Realistic hardware Mesa WebGL vendor/renderer pairs for AMD `x86_64` Linux desktops.
pub const LINUX_AMD_GPUS: &[(&str, &str)] = &[
    (
        "AMD",
        "AMD Radeon Graphics (radeonsi, renoir, LLVM 15.0.7, DRM 3.49)",
    ),
    (
        "AMD",
        "AMD Radeon RX 6600 (radeonsi, navi23, LLVM 15.0.7, DRM 3.49)",
    ),
];

/// Valid WebGL vendor/renderer pairs offered on Linux personas (hardware Mesa
/// first, plus legacy `llvmpipe` kept for stored-persona backwards compatibility).
pub const WEBGL_PAIRS: &[(&str, &str)] = &[
    ("Intel", "Mesa Intel(R) Iris(R) Xe Graphics (ADL GT2)"),
    ("Intel", "Mesa Intel(R) UHD Graphics 630 (CFL GT2)"),
    ("Intel", "Mesa Intel(R) UHD Graphics 620 (KBL GT2)"),
    (
        "AMD",
        "AMD Radeon Graphics (radeonsi, renoir, LLVM 15.0.7, DRM 3.49)",
    ),
    (
        "AMD",
        "AMD Radeon RX 6600 (radeonsi, navi23, LLVM 15.0.7, DRM 3.49)",
    ),
    ("Mesa", "llvmpipe, or similar"),
];

/// What the browser says of itself: its user agent and the values with it.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ua {
    pub user_agent: String,
    pub platform: String,
    pub oscpu: String,
    pub app_version: String,
}

/// A screen of the system: its size in CSS pixels and its pixel ratio, the
/// most common first.
#[derive(Debug, Deserialize)]
pub struct OsScreen(pub u16, pub u16, pub f64);

/// A WebGL vendor and renderer, and how many recorded machines had it.
#[derive(Debug, Deserialize)]
pub struct OsGpu(pub String, pub String, pub f64);

/// The speech voices a system lists, by the language of its display: Camoufox's
/// voice objects (`name`, `lang`, `voiceUri`, `isDefault`, `isLocalService`).
#[derive(Debug, Deserialize)]
pub struct VoicePacks {
    pub fallback: String,
    pub packs: BTreeMap<String, Vec<Value>>,
}

/// Windows or macOS, as a browser on it shows itself.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct System {
    pub ua: Ua,
    pub screens: Vec<OsScreen>,
    /// The task bar's or menu bar's and dock's height.
    pub bar: u16,
    pub color_depth: u8,
    pub webgl: Vec<OsGpu>,
    pub fonts: Fonts,
    pub voices: VoicePacks,
    pub media: Media,
}

#[allow(clippy::expect_used, reason = "build-time table; verified by test")]
static WINDOWS_TABLE: LazyLock<System> =
    LazyLock::new(|| serde_json::from_str(WINDOWS).expect("data/windows.json"));
#[allow(clippy::expect_used, reason = "build-time table; verified by test")]
static MACOS_TABLE: LazyLock<System> =
    LazyLock::new(|| serde_json::from_str(MACOS).expect("data/macos.json"));

/// Windows' or macOS' table; none for Linux, the machine's own.
pub fn system(os: BrowserOs) -> Option<&'static System> {
    match os {
        BrowserOs::Linux => None,
        BrowserOs::Windows => Some(&WINDOWS_TABLE),
        BrowserOs::MacOs => Some(&MACOS_TABLE),
    }
}

#[derive(Debug, Deserialize)]
struct LinuxUa {
    ua: Ua,
}

#[allow(clippy::expect_used, reason = "build-time table; verified by test")]
static LINUX_UA: LazyLock<Ua> = LazyLock::new(|| {
    serde_json::from_str::<LinuxUa>(LINUX_UA_JSON)
        .expect("data/linux-ua.json")
        .ua
});

/// What a browser on `os` says of itself: Linux an `x86_64` desktop's.
pub fn ua_of(os: BrowserOs) -> &'static Ua {
    system(os).map_or(&LINUX_UA, |s| &s.ua)
}

pub fn fonts_of(os: BrowserOs) -> &'static Fonts {
    system(os).map_or(&LINUX_FONTS, |s| &s.fonts)
}

pub fn media_of(os: BrowserOs) -> &'static Media {
    system(os).map_or(&LINUX_MEDIA, |s| &s.media)
}

/// The WebGL pairs Firefox reports on `os`.
pub fn webgl_pairs(os: BrowserOs) -> Box<dyn Iterator<Item = (&'static str, &'static str)>> {
    match system(os) {
        None => Box::new(WEBGL_PAIRS.iter().copied()),
        Some(s) => Box::new(s.webgl.iter().map(|g| (g.0.as_str(), g.1.as_str()))),
    }
}

#[derive(Debug, Deserialize)]
pub struct FontGroup {
    pub id: String,
    /// `bundle`: all of it or none; `alacarte`: some of its fonts.
    pub kind: String,
    /// How often a machine has it.
    pub prob: f64,
    pub fonts: Vec<String>,
    /// For `alacarte`: how many of its fonts a machine has, with weights.
    #[serde(default)]
    pub sizes: Vec<Weighted>,
}

#[derive(Debug, Deserialize)]
pub struct Weighted {
    pub n: usize,
    pub w: f64,
}

#[derive(Debug, Deserialize)]
pub struct Fonts {
    /// On every machine of the system.
    pub essential: Vec<String>,
    pub groups: Vec<FontGroup>,
    /// Every family a browser on the system can show (Windows and macOS: what
    /// the person's own fonts are searched for).
    #[serde(default)]
    pub shown: Vec<String>,
    /// The families a page looks for to tell the system.
    #[serde(default)]
    pub markers: Vec<String>,
    /// What the browser carries itself, never the person's to give.
    #[serde(default)]
    pub carried: Vec<String>,
}

/// A sound card or a headset: its microphones and outputs, as the system names
/// them, and how common it is.
#[derive(Debug, Deserialize)]
pub struct Card {
    pub w: f64,
    pub mics: Vec<String>,
    pub outs: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct Camera {
    pub w: f64,
    pub cam: String,
}

#[derive(Debug, Deserialize)]
pub struct Media {
    pub cards: Vec<Card>,
    pub headsets: Vec<Card>,
    pub cameras: Vec<Camera>,
}

#[derive(Debug, Deserialize)]
struct Voices {
    speechd: Value,
}

#[allow(clippy::expect_used, reason = "build-time table; verified by test")]
pub static LINUX_FONTS: LazyLock<Fonts> =
    LazyLock::new(|| serde_json::from_str(FONTS).expect("data/linux-fonts.json"));
#[allow(clippy::expect_used, reason = "build-time table; verified by test")]
pub static LINUX_MEDIA: LazyLock<Media> =
    LazyLock::new(|| serde_json::from_str(MEDIA).expect("data/linux-media.json"));
/// speech-dispatcher's voices (`voices:speechd`).
#[allow(clippy::expect_used, reason = "build-time table; verified by test")]
pub static LINUX_SPEECHD: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str::<Voices>(VOICES)
        .expect("data/linux-voices.json")
        .speechd
});

/// The country a zone belongs to and its principal place (degrees), from the
/// image's `zone.tab`; none for zones of no country (UTC, Etc/…).
pub fn zone_place(zone: &str) -> Option<(&'static str, (f64, f64))> {
    ZONE_PLACES.lines().find_map(|l| {
        let mut parts = l.split(' ');
        (parts.next() == Some(zone))
            .then(|| Some((parts.next()?, iso6709(parts.next()?)?)))
            .flatten()
    })
}

/// The country of the zone whose principal place is nearest `point`.
pub fn nearest_country(point: (f64, f64)) -> Option<&'static str> {
    ZONE_PLACES
        .lines()
        .filter_map(|l| {
            let mut parts = l.split(' ').skip(1);
            let country = parts.next()?;
            Some((country, distance_km(point, iso6709(parts.next()?)?)))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(c, _)| c)
}

/// `+5230+01322` (±DDMM±DDDMM, or with seconds) → (52.5, 13.37).
fn iso6709(s: &str) -> Option<(f64, f64)> {
    let split = s[1..].find(['+', '-'])? + 1;
    let part = |p: &str, deg: usize| -> Option<f64> {
        let sign = if p.starts_with('-') { -1.0 } else { 1.0 };
        let digits = &p[1..];
        let d: f64 = digits.get(..deg)?.parse().ok()?;
        let m: f64 = digits.get(deg..deg + 2)?.parse().ok()?;
        let sec: f64 = digits
            .get(deg + 2..)
            .filter(|x| !x.is_empty())
            .map_or(Some(0.0), |x| x.parse().ok())?;
        Some(sign * (d + m / 60.0 + sec / 3600.0))
    };
    Some((part(&s[..split], 2)?, part(&s[split..], 3)?))
}

const EARTH_KM: f64 = 6371.0;

/// Great-circle distance between two points in degrees.
pub fn distance_km(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (from_lat, to_lat) = (a.0.to_radians(), b.0.to_radians());
    let (d_lat, d_lon) = (to_lat - from_lat, (b.1 - a.1).to_radians());
    let h = (d_lat / 2.0).sin().powi(2) + from_lat.cos() * to_lat.cos() * (d_lon / 2.0).sin().powi(2);
    2.0 * EARTH_KM * h.sqrt().asin()
}

/// A seeded generator (SplitMix64): the same seed draws the same device on
/// every version of the app.
#[derive(Debug, Clone)]
pub struct Draw(u64);

impl Draw {
    /// `salt` keeps the draws of one table apart from another's.
    pub const fn new(seed: u64, salt: u64) -> Self {
        Self(seed ^ salt)
    }

    pub const fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// In [0, 1).
    #[allow(clippy::cast_precision_loss, reason = "53 bits, exactly representable")]
    pub fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// One index of `weights`, as often as its weight says.
    pub fn weighted(&mut self, weights: &[f64]) -> usize {
        let mut roll = self.unit() * weights.iter().sum::<f64>();
        for (i, w) in weights.iter().enumerate() {
            if roll < *w {
                return i;
            }
            roll -= w;
        }
        weights.len().saturating_sub(1)
    }

    /// `n` of `items`, in their order.
    #[allow(clippy::cast_possible_truncation, reason = "a table's length")]
    pub fn sample<'a>(&mut self, items: &'a [String], n: usize) -> Vec<&'a String> {
        let mut left: Vec<usize> = (0..items.len()).collect();
        let mut picked = Vec::new();
        while picked.len() < n.min(items.len()) {
            let i = (self.next() % left.len() as u64) as usize;
            picked.push(left.swap_remove(i));
        }
        picked.sort_unstable();
        picked.into_iter().map(|i| &items[i]).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_table_reads_and_every_zone_has_its_place() {
        assert!(LINUX_FONTS.essential.len() > 200);
        assert!(
            LINUX_FONTS
                .groups
                .iter()
                .all(|g| ["bundle", "alacarte"].contains(&g.kind.as_str()))
        );
        assert!(!LINUX_MEDIA.cards.is_empty() && !LINUX_MEDIA.cameras.is_empty());
        assert!(
            LINUX_SPEECHD["languages"]
                .as_array()
                .is_some_and(|l| l.len() > 100)
        );
        for os in [BrowserOs::Windows, BrowserOs::MacOs] {
            let s = system(os).unwrap();
            assert!(s.ua.user_agent.contains("Firefox/") && s.ua.user_agent.contains(&s.ua.oscpu));
            assert!(!s.screens.is_empty() && !s.webgl.is_empty() && !s.media.cards.is_empty());
            assert!(s.fonts.markers.iter().all(|m| s.fonts.essential.contains(m)));
            assert!(s.voices.packs.contains_key(&s.voices.fallback));
        }
        assert_eq!(zone_place("Europe/Berlin").map(|p| p.0), Some("DE"));
        assert_eq!(zone_place("UTC"), None);
        for l in ZONE_PLACES.lines() {
            let zone = l.split(' ').next().unwrap();
            assert!(zone_place(zone).is_some(), "{l}");
        }
    }

    #[test]
    fn places_read_as_degrees_and_the_nearest_zone_names_the_country() {
        let (lat, lon) = iso6709("+5230+01322").unwrap();
        assert!((lat - 52.5).abs() < 1e-9 && (lon - 13.366_666).abs() < 1e-4);
        let (lat, lon) = iso6709("-345600-0582300").unwrap();
        assert!((lat + 34.933_333).abs() < 1e-4 && (lon + 58.383_333).abs() < 1e-4);
        assert_eq!(nearest_country((48.85, 2.35)), Some("FR"));
        assert_eq!(nearest_country((55.75, 37.62)), Some("RU"));
        assert!((distance_km((52.52, 13.40), (48.14, 11.58)) - 504.0).abs() < 5.0);
    }

    #[test]
    fn a_draw_is_the_same_for_a_seed_and_differs_between_seeds() {
        let a: Vec<u64> = (0..4).map(|_| Draw::new(1, 2).next()).collect();
        assert!(a.windows(2).all(|w| w[0] == w[1]));
        let mut d = Draw::new(1, 2);
        let mut e = Draw::new(3, 2);
        assert_ne!(d.next(), e.next());
        assert!((0..1000).all(|_| (0.0..1.0).contains(&d.unit())));
        let items: Vec<String> = (0..10).map(|i| i.to_string()).collect();
        let picked = d.sample(&items, 4);
        assert_eq!(picked.len(), 4);
        assert!(
            picked
                .windows(2)
                .all(|w| w[0].parse::<u8>().unwrap() < w[1].parse::<u8>().unwrap())
        );
        assert_eq!(d.weighted(&[0.0, 1.0, 0.0]), 1);
    }
}
