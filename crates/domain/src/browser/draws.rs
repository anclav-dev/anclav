//! The persona's draws from its system's tables (ADR 0013): its fonts, its
//! media devices' names and its WebGL pair, from its seed, so profiles differ
//! and each stays the same from one start to the next.

use serde_json::{Map, Value, json};

use super::persona::BrowserPersona;
use super::settings::{BrowserOs, FontGroups, Media};
use super::tables::{Card, Draw, OsGpu, fonts_of, media_of};

/// Salts that keep each table's draw apart.
const FONT_SALT: u64 = 0x666f_6e74;
const MEDIA_SALT: u64 = 0x6d65_6469;
const GPU_SALT: u64 = 0x6770_7573;
const CPU_SALT: u64 = 0x6370_7573;

impl BrowserPersona {
    /// The fonts every machine of its system has, and the groups this one
    /// installed: chosen, or drawn as often as machines have them. A group
    /// installed in parts gives a drawn number of its fonts. Groups of another
    /// system count as «Auto».
    pub fn font_list(&self) -> Vec<String> {
        let os = self.os();
        let table = fonts_of(os);
        let mut draw = Draw::new(self.seed(), FONT_SALT);
        let chosen = self.fonts().custom().filter(|g| g.fit(os)).map(FontGroups::ids);
        let mut fonts = table.essential.clone();
        for group in &table.groups {
            let roll = draw.unit();
            let has = chosen.map_or(roll < group.prob, |ids| ids.contains(&group.id));
            if !has {
                continue;
            }
            if group.kind == "alacarte" {
                let weights: Vec<f64> = group.sizes.iter().map(|s| s.w).collect();
                let n = group.sizes.get(draw.weighted(&weights)).map_or(1, |s| s.n);
                fonts.extend(draw.sample(&group.fonts, n).into_iter().cloned());
            } else {
                fonts.extend(group.fonts.iter().cloned());
            }
        }
        fonts.sort();
        fonts.dedup();
        fonts
    }

    /// A sound card drawn by how common it is gives the first microphone and
    /// output, headsets the next; cameras are drawn apart; each named as its
    /// system names it. On Linux `PulseAudio` lists a «Monitor of» source for
    /// every output, as Firefox there shows it.
    pub(super) fn media_keys(&self, media: Media) -> Map<String, Value> {
        let table = media_of(self.os());
        let mut draw = Draw::new(self.seed(), MEDIA_SALT);
        let card_weights: Vec<f64> = table.cards.iter().map(|c| c.w).collect();
        let card = &table.cards[draw.weighted(&card_weights)];
        let headsets = table.headsets.iter();
        let devices: Vec<_> = std::iter::once(card).chain(headsets).enumerate().collect();
        let (n_mics, n_cams, n_outs) = media.counts();
        let pick = |n: u8, side: fn(&Card) -> &Vec<String>| -> Vec<(String, String)> {
            devices
                .iter()
                .filter_map(|(i, d)| side(d).first().map(|l| (l.clone(), format!("hw-{}", i + 1))))
                .take(usize::from(n))
                .collect()
        };
        let outs = pick(n_outs, |d| &d.outs);
        let mut mics = pick(n_mics, |d| &d.mics);
        if self.os() == BrowserOs::Linux {
            mics.extend(outs.iter().map(|(l, g)| (format!("Monitor of {l}"), g.clone())));
        }
        // Each camera another model: a drawn one is out of the next draw.
        let mut cam_weights: Vec<f64> = table.cameras.iter().map(|c| c.w).collect();
        let cams: Vec<(String, String)> = (0..n_cams
            .min(u8::try_from(table.cameras.len()).unwrap_or(u8::MAX)))
            .map(|i| {
                let at = draw.weighted(&cam_weights);
                cam_weights[at] = 0.0;
                (table.cameras[at].cam.clone(), format!("cam-{}", i + 1))
            })
            .collect();
        let split = |list: &[(String, String)]| -> (Value, Value) {
            (
                json!(list.iter().map(|(l, _)| l).collect::<Vec<_>>()),
                json!(list.iter().map(|(_, g)| g).collect::<Vec<_>>()),
            )
        };
        let mut c = Map::new();
        c.insert("mediaDevices:enabled".into(), json!(true));
        for (count, labels, groups, list) in [
            (
                "mediaDevices:micros",
                "mediaDevices:microphoneLabels",
                "mediaDevices:microphoneGroups",
                &mics,
            ),
            (
                "mediaDevices:webcams",
                "mediaDevices:webcamLabels",
                "mediaDevices:webcamGroups",
                &cams,
            ),
            (
                "mediaDevices:speakers",
                "mediaDevices:speakerLabels",
                "mediaDevices:speakerGroups",
                &outs,
            ),
        ] {
            let (l, g) = split(list);
            c.insert(count.into(), json!(list.len()));
            c.insert(labels.into(), l);
            c.insert(groups.into(), g);
        }
        c
    }

    /// A graphics card of `gpus`, as often as recorded machines have it.
    pub(super) fn drawn_gpu<'a>(&self, gpus: &'a [OsGpu]) -> Option<&'a OsGpu> {
        let weights: Vec<f64> = gpus.iter().map(|g| g.2).collect();
        gpus.get(Draw::new(self.seed(), GPU_SALT).weighted(&weights))
    }

    /// Whether an x86 machine's CPU is Intel's (else AMD's), as often as
    /// Camoufox's recorded machines have one.
    pub(super) fn drawn_intel(&self) -> bool {
        Draw::new(self.seed(), CPU_SALT).unit() < INTEL_SHARE
    }
}

/// Of x86 machines, this many have Intel's CPU (Camoufox's
/// `launcher-constants.json`, `x86IntelShare`).
const INTEL_SHARE: f64 = 0.8136;
