//! What a page reads from WebGL beside the vendor and renderer (ADR 0013): the
//! limits, extensions and shader precisions of the device recorded most often
//! behind each pair Windows and macOS offer. From scrapfly's fpgen model at the
//! release the pinned Camoufox uses, changed for the pinned Firefox
//! as Camoufox's launcher changes it; `scripts/browser-data` writes
//! `data/webgl.json`. Linux's pair is the machine's own renderer, whose values
//! are its own: it has none here.

use std::sync::LazyLock;

use serde::Deserialize;
use serde_json::{Map, Value};

const WEBGL: &str = include_str!("data/webgl.json");

/// The x86 CPU maker an integrated GPU sits beside.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CpuMaker {
    Intel,
    Amd,
}

/// One recorded device: its pair, the CPU it implies, whether it has WebGL2,
/// and its `webGl:*` and `webGl2:*` keys.
#[derive(Debug, Deserialize)]
pub struct WebGlDevice {
    pub vendor: String,
    pub renderer: String,
    pub cpu: Option<CpuMaker>,
    pub webgl2: bool,
    pub config: Map<String, Value>,
}

#[derive(Deserialize)]
struct Devices {
    devices: Vec<WebGlDevice>,
}

#[allow(
    clippy::expect_used,
    reason = "the table is part of the build; a test reads it"
)]
static DEVICES: LazyLock<Vec<WebGlDevice>> = LazyLock::new(|| {
    serde_json::from_str::<Devices>(WEBGL)
        .expect("data/webgl.json")
        .devices
});

/// The recorded device behind a pair, if one is.
pub fn webgl_device(vendor: &str, renderer: &str) -> Option<&'static WebGlDevice> {
    DEVICES
        .iter()
        .find(|d| d.vendor == vendor && d.renderer == renderer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browser::settings::BrowserOs;
    use crate::browser::tables::webgl_pairs;

    /// `MAX_TEXTURE_SIZE`; `RENDERER`, which Firefox gives as the pair's renderer.
    const MAX_TEXTURE_SIZE: &str = "3379";
    const RENDERER: &str = "7937";

    #[test]
    fn every_pair_windows_and_macos_offer_has_its_recorded_parameters() {
        for os in [BrowserOs::Windows, BrowserOs::MacOs] {
            for (vendor, renderer) in webgl_pairs(os) {
                let d = webgl_device(vendor, renderer).expect(renderer);
                let c = &d.config;
                assert!(c["webGl:parameters"][MAX_TEXTURE_SIZE].as_u64().unwrap() >= 4096);
                assert_eq!(c["webGl:parameters"][RENDERER], renderer);
                assert!(c["webGl:supportedExtensions"].as_array().unwrap().len() > 10);
                assert!(c["webGl:shaderPrecisionFormats"].as_object().unwrap().len() >= 12);
                assert_eq!(d.webgl2, c.contains_key("webGl2:parameters"), "{renderer}");
                for key in c.keys() {
                    assert!(
                        ["parameters", "supportedExtensions", "shaderPrecisionFormats"]
                            .iter()
                            .any(|k| *key == format!("webGl:{k}") || *key == format!("webGl2:{k}")),
                        "a key of the pinned build: {key}"
                    );
                }
            }
        }
        assert!(webgl_pairs(BrowserOs::Linux).all(|(v, r)| webgl_device(v, r).is_none()));
    }

    #[test]
    fn an_integrated_gpu_names_its_cpu_maker() {
        let maker = |r: &str| {
            DEVICES
                .iter()
                .find(|d| d.renderer.contains(r))
                .and_then(|d| d.cpu)
        };
        assert_eq!(maker("Intel(R) HD Graphics 400"), Some(CpuMaker::Intel));
        assert_eq!(maker("Radeon HD 3200"), Some(CpuMaker::Amd));
        assert_eq!(maker("GeForce GTX 980"), None, "a card fits either");
        assert_eq!(maker("Arc(TM) A750"), None, "a card fits either");
    }
}
