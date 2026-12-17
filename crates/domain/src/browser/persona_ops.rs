//! Mutations and presets on [`BrowserPersona`]: applying one [`BrowserChange`],
//! resetting to match the Linux machine (`matched_device`), and managing
//! installed extensions.

use rand::Rng;

use super::addons::{ADDONS_MAX, AddonError, AddonId, BrowserAddon};
use super::persona::{
    BrowserChange, BrowserPersona, PERSONA_RESOLVER, PersonaError, drawn_screen, screens_of,
};
use super::resolve::COMMON_CORES;
use super::settings::{
    BrowserOs, FontGroups, Media, Noise, START_PAGES_MAX, Setting, SettingError, Voices, WebGlPair, WebRtc,
    cores,
};
use super::tables::{fonts_of, webgl_pairs};

/// Coherent media device presets used when randomizing a browser fingerprint.
const RENEW_MEDIA_CHOICES: [(u8, u8, u8); 4] = [(1, 0, 1), (1, 1, 1), (2, 0, 2), (0, 0, 0)];

impl BrowserPersona {
    /// The same persona with one setting changed.
    pub fn changed(&self, change: BrowserChange) -> Result<Self, PersonaError> {
        let mut p = self.clone();
        p.apply(change)?;
        Ok(p)
    }

    pub(super) fn apply(&mut self, change: BrowserChange) -> Result<(), PersonaError> {
        match change {
            BrowserChange::Os(v) => {
                let before = self.os();
                self.os = v;
                let os = self.os();
                if os != before {
                    self.webgl = Setting::Auto;
                    self.fonts = Setting::Auto;
                    self.voices = Setting::Auto;
                    let screens = screens_of(os);
                    if !screens.iter().any(|(w, h, _)| (*w, *h) == self.screen()) {
                        (self.width, self.height) = (screens[0].0, screens[0].1);
                    }
                }
            }
            BrowserChange::Screen(s) => {
                let other = Self::on(self.os(), s, self.seed)?;
                (self.width, self.height) = (other.width, other.height);
            }
            BrowserChange::Languages(v) => self.languages = v,
            BrowserChange::Timezone(v) => self.timezone = v,
            BrowserChange::Geolocation(v) => self.geolocation = v,
            BrowserChange::AutoGeo(on) => self.auto_geo = on,
            BrowserChange::WebRtc(v) => self.webrtc = v,
            BrowserChange::NoisePreset(preset) => self.noise = Noise::from_preset(preset),
            BrowserChange::Canvas(on) => self.noise.canvas = on,
            BrowserChange::Audio(on) => self.noise.audio = on,
            BrowserChange::Text(on) => self.noise.text = on,
            BrowserChange::WebGl(v) => self.webgl = v,
            BrowserChange::Fonts(v) => self.fonts = v,
            BrowserChange::Cores(v) => {
                if let Setting::Custom(n) = v {
                    cores(n)?;
                }
                self.cores = v;
            }
            BrowserChange::Media(v) => self.media = v,
            BrowserChange::Voices(v) => self.voices = v,
            BrowserChange::Dnt(on) => self.dnt = on,
            BrowserChange::StartPages(pages) => {
                if pages.len() > START_PAGES_MAX {
                    return Err(SettingError::StartPages.into());
                }
                self.start_pages = pages;
            }
            BrowserChange::RestoreSession(on) => self.restore_session = on,
            BrowserChange::Theme(t) => self.theme = t,
            BrowserChange::Ublock(on) => self.ublock_enabled = on,
            BrowserChange::AgentControl(on) => self.agent_control = on,
        }
        Ok(())
    }

    /// Randomizes all coherent device fingerprint traits for the active OS
    /// («New fingerprint») — seed, screen, WebGL pair, cores (`<= machine_cores`),
    /// font groups, media devices, and voices — while keeping proxy-aligned Place
    /// settings (`languages`, `timezone`, `geolocation`, `auto_geo`, `webrtc`)
    /// untouched.
    #[must_use]
    pub fn renewed_for(&self, machine_cores: u8, rng: &mut impl Rng) -> Self {
        let os = self.os();
        let mut seed: u64 = rng.random();
        if seed == self.seed {
            seed = seed.wrapping_add(1);
        }
        let (width, height) = pick_other_screen(os, self.screen(), rng);
        let webgl = pick_webgl(os, self.webgl.custom(), rng);
        let cores = pick_cores(machine_cores, self.cores.custom().copied(), rng);
        let fonts = pick_fonts(os, self.fonts.custom(), rng);
        let media = pick_media(self.media.custom().copied(), rng);
        let voices = pick_voices(os, rng);
        Self {
            resolver: PERSONA_RESOLVER,
            width,
            height,
            seed,
            webgl,
            fonts,
            cores,
            media,
            voices,
            ..self.clone()
        }
    }

    /// Resets identity and place overrides back to «Auto» so the browser matches
    /// the Linux machine and exit, keeping a valid Linux screen (or redrawing one).
    #[must_use]
    pub fn matched_device(&self, rng: &mut impl Rng) -> Self {
        let screen = if screens_of(BrowserOs::Linux)
            .iter()
            .any(|(w, h, _)| (*w, *h) == self.screen())
        {
            self.screen()
        } else {
            drawn_screen(BrowserOs::Linux, rng)
        };
        Self {
            width: screen.0,
            height: screen.1,
            os: Setting::Auto,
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
            ..self.clone()
        }
    }

    pub fn add_addon(&mut self, addon: BrowserAddon) -> Result<(), AddonError> {
        if self.addons.iter().any(|a| a.id == addon.id) {
            return Err(AddonError::Duplicate(addon.id.as_str().to_owned()));
        }
        if self.addons.len() >= ADDONS_MAX {
            return Err(AddonError::TooMany);
        }
        self.addons.push(addon);
        Ok(())
    }

    pub fn set_addon_enabled(&mut self, id: &AddonId, enabled: bool) -> Result<(), AddonError> {
        let Some(addon) = self.addons.iter_mut().find(|a| &a.id == id) else {
            return Err(AddonError::NotFound(id.as_str().to_owned()));
        };
        addon.enabled = enabled;
        Ok(())
    }

    pub fn remove_addon(&mut self, id: &AddonId) -> Result<(), AddonError> {
        let before = self.addons.len();
        self.addons.retain(|a| &a.id != id);
        if self.addons.len() == before {
            return Err(AddonError::NotFound(id.as_str().to_owned()));
        }
        Ok(())
    }
}

fn pick_other_screen(os: BrowserOs, current: (u16, u16), rng: &mut impl Rng) -> (u16, u16) {
    let other: Vec<(u16, u16)> = screens_of(os)
        .into_iter()
        .map(|(w, h, _)| (w, h))
        .filter(|&s| s != current)
        .collect();
    if other.is_empty() {
        current
    } else {
        other[rng.random_range(0..other.len())]
    }
}

fn pick_webgl(os: BrowserOs, current: Option<&WebGlPair>, rng: &mut impl Rng) -> Setting<WebGlPair> {
    let all: Vec<(&str, &str)> = webgl_pairs(os).collect();
    if all.is_empty() {
        return Setting::Auto;
    }
    let current_pair = current.map(|p| (p.vendor(), p.renderer()));
    let candidates: Vec<(&str, &str)> = if all.len() > 1 {
        all.iter().copied().filter(|&p| Some(p) != current_pair).collect()
    } else {
        all
    };
    let (vendor, renderer) = candidates[rng.random_range(0..candidates.len())];
    WebGlPair::new(vendor, renderer).map_or(Setting::Auto, Setting::Custom)
}

fn pick_cores(machine_cores: u8, current: Option<u8>, rng: &mut impl Rng) -> Setting<u8> {
    let limit = machine_cores.max(1);
    let common: Vec<u8> = COMMON_CORES.into_iter().filter(|&c| c <= limit).collect();
    if common.is_empty() {
        return Setting::Custom(1);
    }
    let candidates: Vec<u8> = if common.len() > 1 {
        common.iter().copied().filter(|&c| Some(c) != current).collect()
    } else {
        common
    };
    Setting::Custom(candidates[rng.random_range(0..candidates.len())])
}

fn pick_fonts(os: BrowserOs, current: Option<&FontGroups>, rng: &mut impl Rng) -> Setting<FontGroups> {
    let groups = &fonts_of(os).groups;
    let mut picked: Vec<String> = groups
        .iter()
        .filter(|g| rng.random_bool(g.prob.clamp(0.0, 1.0)))
        .map(|g| g.id.clone())
        .collect();
    if !groups.is_empty() && current.is_some_and(|prev| prev.ids() == picked.as_slice()) {
        let id = &groups[rng.random_range(0..groups.len())].id;
        if let Some(pos) = picked.iter().position(|x| x == id) {
            picked.remove(pos);
        } else {
            picked.push(id.clone());
        }
    }
    FontGroups::try_from(picked).map_or(Setting::Auto, Setting::Custom)
}

fn pick_media(current: Option<Media>, rng: &mut impl Rng) -> Setting<Media> {
    let current_counts = current.map(Media::counts);
    let candidates: Vec<(u8, u8, u8)> = RENEW_MEDIA_CHOICES
        .into_iter()
        .filter(|&c| Some(c) != current_counts)
        .collect();
    let (mics, cams, speakers) = candidates[rng.random_range(0..candidates.len())];
    Media::new(mics, cams, speakers).map_or(Setting::Auto, Setting::Custom)
}

fn pick_voices(os: BrowserOs, rng: &mut impl Rng) -> Setting<Voices> {
    match os {
        BrowserOs::Linux if rng.random_bool(0.5) => Setting::Custom(Voices::SpeechDispatcher),
        BrowserOs::Linux | BrowserOs::Windows | BrowserOs::MacOs => Setting::Auto,
    }
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;
    use crate::browser::settings::{GeoPoint, LanguageTag, Languages};
    use crate::{Device, Resources, Timezone};

    #[test]
    fn renewed_for_randomizes_device_traits_and_preserves_place_settings() {
        let mut rng = StdRng::seed_from_u64(3);
        let device = Device::generate(&mut StdRng::seed_from_u64(7), "");
        let langs = Setting::Custom(
            Languages::try_from(vec![
                LanguageTag::try_from("fr-FR".to_owned()).unwrap(),
                LanguageTag::try_from("fr".to_owned()).unwrap(),
            ])
            .unwrap(),
        );
        let mut chosen = BrowserPersona::new((1920, 1080), 42).unwrap();
        for change in [
            BrowserChange::Os(Setting::Custom(BrowserOs::Windows)),
            BrowserChange::Dnt(true),
            BrowserChange::Languages(langs),
            BrowserChange::Timezone(Setting::Custom(
                Timezone::try_from("Europe/Paris".to_owned()).unwrap(),
            )),
            BrowserChange::Geolocation(Setting::Custom(GeoPoint::new(48.85, 2.35).unwrap())),
            BrowserChange::AutoGeo(false),
            BrowserChange::WebRtc(WebRtc::Off),
        ] {
            chosen = chosen.changed(change).unwrap();
        }
        let machine = Resources {
            cores: 6,
            ..Resources::default()
        };
        let renewed: Vec<_> = (0..20)
            .map(|_| chosen.renewed_for(machine.cores, &mut rng))
            .collect();
        for again in &renewed {
            assert_ne!(again.seed(), chosen.seed());
            assert_ne!(again.screen(), chosen.screen());
            assert!(matches!(again.webgl(), Setting::Custom(p) if p.of(BrowserOs::Windows)));
            assert!(
                matches!(again.cores(), Setting::Custom(n) if *n <= machine.cores && COMMON_CORES.contains(n))
            );
            assert!(matches!(again.fonts(), Setting::Custom(g) if g.fit(BrowserOs::Windows)));
            assert!(matches!(again.media(), Setting::Custom(_)));
            assert_eq!(again.voices(), &Setting::Auto);
            assert_eq!(
                (
                    again.os_setting(),
                    again.dnt(),
                    again.languages(),
                    again.timezone(),
                    again.geolocation(),
                    again.auto_geo(),
                    again.webrtc(),
                ),
                (
                    chosen.os_setting(),
                    chosen.dnt(),
                    chosen.languages(),
                    chosen.timezone(),
                    chosen.geolocation(),
                    chosen.auto_geo(),
                    chosen.webrtc(),
                ),
            );
            let res = again.resolve(&device, &machine, None);
            assert_eq!(res.blocks().count(), 0, "{:?}", res.findings);
        }
        assert!(
            renewed
                .iter()
                .any(|p| p.geometry().outer != chosen.geometry().outer)
        );
        let linux = BrowserPersona::generate(&mut rng);
        let one_core = Resources {
            cores: 1,
            ..Resources::default()
        };
        let linux_renewed = linux.renewed_for(1, &mut rng);
        assert_eq!(linux_renewed.cores(), &Setting::Custom(1));
        assert_eq!(
            linux_renewed.resolve(&device, &one_core, None).blocks().count(),
            0
        );
    }
}
