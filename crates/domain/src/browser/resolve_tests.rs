use rand::SeedableRng;
use rand::rngs::StdRng;
use serde_json::json;

use super::*;
use crate::browser::persona::BrowserChange;
use crate::browser::resolve_place::accept_language;
use crate::browser::settings::{
    BrowserOs, BrowserTheme, FontGroups, GeoPoint, LanguageTag, Languages, Media, Voices, WebGlPair, WebRtc,
};
use crate::browser::tables::WEBGL_PAIRS;
use crate::names::{Locale, Timezone};

/// A machine with six cores.
const MACHINE: Resources = Resources {
    cores: 6,
    memory_mib: 4096,
    disk_mib: 65536,
};

fn device() -> Device {
    let mut d = Device::generate(&mut StdRng::seed_from_u64(1), "");
    d.timezone = Timezone::try_from("Europe/Berlin").unwrap();
    d.locale = Locale::try_from("de_DE.UTF-8").unwrap();
    d
}

fn persona() -> BrowserPersona {
    BrowserPersona::new((1440, 900), 7).unwrap()
}

fn with(changes: Vec<BrowserChange>) -> BrowserPersona {
    changes.into_iter().fold(persona(), |p, c| p.changed(c).unwrap())
}

fn langs(tags: &[&str]) -> Setting<Languages> {
    let tags: Vec<_> = tags
        .iter()
        .map(|t| LanguageTag::try_from((*t).to_owned()).unwrap())
        .collect();
    Setting::Custom(Languages::try_from(tags).unwrap())
}

fn codes(r: &Resolution) -> Vec<(BrowserSetting, Level, &Finding)> {
    r.findings
        .iter()
        .map(|f| (f.setting, f.level, &f.finding))
        .collect()
}

fn pref<'a>(r: &'a Resolution, name: &str) -> Option<&'a Value> {
    r.prefs.iter().find(|(n, _)| *n == name).map(|(_, v)| v)
}

#[test]
fn auto_follows_the_machine_and_finds_nothing() {
    let r = persona().resolve(&device(), &MACHINE, None);
    let c = &r.config;
    assert_eq!(c["navigator.hardwareConcurrency"], 6);
    assert_eq!(c["timezone"], "Europe/Berlin");
    assert_eq!(c["navigator.language"], "de-DE");
    assert_eq!(c["navigator.languages"], json!(["de-DE", "de", "en-US", "en"]));
    assert_eq!(
        c["headers.Accept-Language"],
        "de-DE,de;q=0.8,en-US;q=0.5,en;q=0.3"
    );
    assert_eq!(c["locale:all"], "de-DE, de, en-US, en");
    assert_eq!(
        (c["screen.width"].clone(), c["screen.availHeight"].clone()),
        (json!(1440), json!(900))
    );
    assert_eq!(
        c["navigator.platform"], "Linux x86_64",
        "an x86_64 desktop, as Camoufox says it"
    );
    let renderer = c["webGl:renderer"].as_str().unwrap();
    assert!(
        !renderer.contains("llvmpipe"),
        "Linux Auto uses hardware Mesa GPU: {renderer}"
    );
    assert!(c.get("geolocation:latitude").is_none());
    assert_eq!(pref(&r, "permissions.default.geo"), Some(&json!(0)));
    assert_eq!(pref(&r, "geo.provider.network.url"), Some(&json!("")));
    // One sound card: its microphone, its output and PulseAudio's monitor of it.
    assert_eq!(
        (
            c["mediaDevices:micros"].clone(),
            c["mediaDevices:speakers"].clone()
        ),
        (json!(2), json!(1))
    );
    assert_eq!(c["mediaDevices:webcams"], 0);
    let mics = c["mediaDevices:microphoneLabels"].as_array().unwrap();
    assert!(mics[1].as_str().unwrap().starts_with("Monitor of "));
    assert_eq!(c["voices"], json!([]));
    assert_eq!(c["voices:blockIfNotDefined"], true);
    assert_eq!(
        pref(&r, "browser.startup.page"),
        Some(&json!(3)),
        "the last session comes back"
    );
    assert_eq!(pref(&r, "privacy.donottrackheader.enabled"), Some(&json!(false)));
    assert!(r.findings.is_empty(), "{:?}", r.findings);
}

#[test]
fn chosen_values_reach_the_browser_together_with_what_derives_from_them() {
    let p = with(vec![
        BrowserChange::Languages(langs(&["fr-FR", "fr", "en-US", "en"])),
        BrowserChange::Timezone(Setting::Custom(Timezone::try_from("Europe/Paris").unwrap())),
        BrowserChange::Geolocation(Setting::Custom(GeoPoint::new(48.8566, 2.3522).unwrap())),
        BrowserChange::Cores(Setting::Custom(4)),
        BrowserChange::Media(Setting::Custom(Media::new(1, 1, 2).unwrap())),
        BrowserChange::Voices(Setting::Custom(Voices::SpeechDispatcher)),
        BrowserChange::WebGl(Setting::Custom(
            WebGlPair::new(WEBGL_PAIRS[0].0, WEBGL_PAIRS[0].1).unwrap(),
        )),
        BrowserChange::Dnt(true),
        BrowserChange::StartPages(vec![
            crate::BrowserUrl::try_from("https://a.example/".to_owned()).unwrap(),
            crate::BrowserUrl::try_from("https://b.example/".to_owned()).unwrap(),
        ]),
        BrowserChange::RestoreSession(false),
    ]);
    let r = p.resolve(&device(), &MACHINE, None);
    let c = &r.config;
    assert_eq!(c["navigator.languages"], json!(["fr-FR", "fr", "en-US", "en"]));
    assert_eq!(
        c["headers.Accept-Language"],
        "fr-FR,fr;q=0.8,en-US;q=0.5,en;q=0.3"
    );
    assert_eq!(
        (c["locale:language"].clone(), c["locale:region"].clone()),
        (json!("fr"), json!("FR"))
    );
    assert_eq!(c["timezone"], "Europe/Paris");
    assert_eq!(c["geolocation:latitude"], 48.8566);
    assert_eq!(
        pref(&r, "permissions.default.geo"),
        Some(&json!(1)),
        "allowed, as the position is set"
    );
    assert_eq!(c["navigator.hardwareConcurrency"], 4);
    assert_eq!(c["mediaDevices:webcams"], 1);
    assert_eq!(c["mediaDevices:speakers"], 2);
    assert_eq!(
        c["mediaDevices:micros"], 3,
        "one microphone and a monitor per output"
    );
    assert!(c["voices:speechd"]["languages"].is_array());
    assert_eq!(c["webGl:vendor"], WEBGL_PAIRS[0].0);
    assert_eq!(
        pref(&r, "privacy.globalprivacycontrol.enabled"),
        Some(&json!(true))
    );
    assert_eq!(
        pref(&r, "browser.startup.homepage"),
        Some(&json!("https://a.example/|https://b.example/"))
    );
    assert_eq!(pref(&r, "browser.startup.page"), Some(&json!(1)));
    assert!(r.findings.is_empty(), "{:?}", r.findings);
    assert!(r.user_js().contains("user_pref(\"browser.startup.page\", 1);\n"));
}

#[test]
fn more_cores_than_the_machine_is_refused_and_the_machines_count_is_used() {
    let r = with(vec![BrowserChange::Cores(Setting::Custom(16))]).resolve(&device(), &MACHINE, None);
    assert_eq!(
        codes(&r),
        [(
            BrowserSetting::Cores,
            Level::Block,
            &Finding::CoresAboveMachine { machine: 6 }
        )]
    );
    assert_eq!(r.config["navigator.hardwareConcurrency"], 6);
    assert_eq!(r.blocks().count(), 1);
    let odd = with(vec![BrowserChange::Cores(Setting::Custom(5))]).resolve(&device(), &MACHINE, None);
    assert_eq!(
        codes(&odd),
        [(
            BrowserSetting::Cores,
            Level::Warn,
            &Finding::CoresUncommon { cores: 5 }
        )]
    );
    assert!(
        persona()
            .changed(BrowserChange::Cores(Setting::Custom(0)))
            .is_err()
    );
}

#[test]
fn language_time_zone_and_position_of_different_countries_warn() {
    let tokyo = Setting::Custom(Timezone::try_from("Asia/Tokyo").unwrap());
    let r = with(vec![BrowserChange::Timezone(tokyo)]).resolve(&device(), &MACHINE, None);
    assert_eq!(
        codes(&r),
        [(
            BrowserSetting::Languages,
            Level::Warn,
            &Finding::LanguageZone {
                zone: "Asia/Tokyo".into(),
                country: "JP".into()
            }
        )]
    );
    let moscow = GeoPoint::new(55.75, 37.62).unwrap();
    let r =
        with(vec![BrowserChange::Geolocation(Setting::Custom(moscow))]).resolve(&device(), &MACHINE, None);
    assert_eq!(
        codes(&r),
        [(
            BrowserSetting::Geolocation,
            Level::Warn,
            &Finding::GeoZone {
                zone: "Europe/Berlin".into(),
                country: "RU".into()
            }
        )]
    );
    // A language without a region and a zone of no country say nothing.
    let utc = Setting::Custom(Timezone::try_from("UTC").unwrap());
    let quiet = with(vec![
        BrowserChange::Languages(langs(&["en"])),
        BrowserChange::Timezone(utc),
    ]);
    assert!(quiet.resolve(&device(), &MACHINE, None).findings.is_empty());
}

#[test]
fn off_switches_warn_and_leave_their_keys_out() {
    let p = with(vec![
        BrowserChange::Audio(true),
        BrowserChange::WebRtc(WebRtc::Off),
    ]);
    let r = p.resolve(&device(), &MACHINE, None);
    assert!(r.config.get("canvas:seed").is_none() && r.config.get("fonts:spacing_seed").is_none());
    assert!(r.config.get("audio:seed").is_some());
    assert_eq!(pref(&r, "media.peerconnection.enabled"), Some(&json!(false)));
    let rows: Vec<BrowserSetting> = r.findings.iter().map(|f| f.setting).collect();
    assert_eq!(
        rows,
        [
            BrowserSetting::Canvas,
            BrowserSetting::Text,
            BrowserSetting::WebRtc
        ]
    );
}

#[test]
fn fonts_are_the_linux_set_drawn_per_profile_or_with_the_groups_chosen() {
    let all = persona().font_list();
    assert_eq!(all, persona().font_list(), "stable for a seed");
    assert!(all.iter().any(|f| f == "DejaVu Sans"));
    let fonts = |seed| BrowserPersona::new((1440, 900), seed).unwrap().font_list();
    assert!((1..40).any(|s| fonts(s) != all), "profiles differ");
    let libre: Vec<String> = vec!["libreoffice".into()];
    let chosen = with(vec![BrowserChange::Fonts(Setting::Custom(
        libre.try_into().unwrap(),
    ))]);
    let with_office = chosen.font_list();
    let only = with(vec![BrowserChange::Fonts(Setting::Custom(
        Vec::<String>::new().try_into().unwrap(),
    ))]);
    assert!(with_office.len() > only.font_list().len());
    assert!(FontGroups::try_from(vec!["windows".to_owned()]).is_err());
}

#[test]
fn a_stored_persona_with_only_screen_and_seed_reads_as_all_auto() {
    let old: BrowserPersona = serde_json::from_str(r#"{"width":1440,"height":900,"seed":7}"#).unwrap();
    assert_eq!(old, persona());
    assert!(old.restore_session());
    let p = with(vec![
        BrowserChange::Languages(langs(&["de-DE"])),
        BrowserChange::Canvas(false),
    ]);
    let json = serde_json::to_string(&p).unwrap();
    assert_eq!(serde_json::from_str::<BrowserPersona>(&json).unwrap(), p);
    let bad = json.replace("\"de-DE\"", "\"xx-XX\"");
    assert!(serde_json::from_str::<BrowserPersona>(&bad).is_err());
    assert!(serde_json::from_str::<BrowserPersona>(r#"{"width":1,"height":1,"seed":1}"#).is_err());
}

#[test]
fn different_profiles_draw_different_canvas_seeds() {
    let a = BrowserPersona::generate(&mut StdRng::seed_from_u64(1))
        .changed(BrowserChange::Canvas(true))
        .unwrap();
    let b = BrowserPersona::generate(&mut StdRng::seed_from_u64(2))
        .changed(BrowserChange::Canvas(true))
        .unwrap();
    assert_ne!(
        a.resolve(&device(), &MACHINE, None).config["canvas:seed"],
        b.resolve(&device(), &MACHINE, None).config["canvas:seed"]
    );
}

#[test]
fn the_window_and_page_are_the_drawn_geometry_and_the_free_area_the_screen() {
    for seed in 0..50 {
        let p = BrowserPersona::new((1366, 768), seed).unwrap();
        let g = p.geometry();
        let r = p.resolve(&device(), &MACHINE, None);
        assert!(
            r.prefs.contains(&("browser.uidensity", json!(g.density.pref()))),
            "the frame the geometry has"
        );
        let c = r.config;
        let keys = |a: &str, b: &str| (c[a].as_u64().unwrap(), c[b].as_u64().unwrap());
        let wide = |(x, y): (u16, u16)| (u64::from(x), u64::from(y));
        assert_eq!(keys("screen.width", "screen.height"), (1366, 768));
        assert_eq!(keys("screen.availWidth", "screen.availHeight"), (1366, 768));
        assert_eq!(keys("window.screenX", "window.screenY"), wide(g.avail_at));
        for unpinned in [
            "window.outerWidth",
            "window.outerHeight",
            "window.innerWidth",
            "window.innerHeight",
        ] {
            assert!(!c.contains_key(unpinned), "{unpinned} must remain dynamic");
        }
        assert_eq!(c["window.devicePixelRatio"], 1);
    }
}

#[test]
fn values_are_checked_as_they_are_made() {
    for bad in ["de_DE", "DE", "xx", "de-de", "de-XX"] {
        assert!(LanguageTag::try_from(bad.to_owned()).is_err(), "{bad}");
    }
    assert!(LanguageTag::try_from("pt-BR".to_owned()).is_ok());
    assert!(GeoPoint::new(91.0, 0.0).is_err());
    assert!(Media::new(5, 0, 0).is_err());
    assert!(WebGlPair::new("NVIDIA Corporation", "GeForce").is_err());
    let six: Vec<LanguageTag> = ["de", "en", "fr", "es", "it", "pt"]
        .iter()
        .map(|t| LanguageTag::try_from((*t).to_owned()).unwrap())
        .collect();
    assert!(Languages::try_from(six).is_err());
    let pages = vec![crate::BrowserUrl::try_from("https://a.example/".to_owned()).unwrap(); 11];
    assert!(persona().changed(BrowserChange::StartPages(pages)).is_err());
    assert_eq!(
        accept_language(Languages::of_locale(&Locale::try_from("C.UTF-8").unwrap()).tags()),
        "en"
    );
}

#[test]
fn the_browser_is_dark_unless_light_is_chosen_its_frame_and_pages_alike() {
    let dark = persona().resolve(&device(), &MACHINE, None);
    assert_eq!(persona().theme(), BrowserTheme::Dark);
    // Its own frame follows the system's colours, as given; no theme is chosen.
    assert_eq!(pref(&dark, "extensions.activeThemeID"), None);
    assert_eq!(
        pref(&dark, "layout.css.prefers-color-scheme.content-override"),
        Some(&json!(0))
    );
    assert_eq!(pref(&dark, "ui.systemUsesDarkTheme"), Some(&json!(1)));
    let light = with(vec![BrowserChange::Theme(BrowserTheme::Light)]).resolve(&device(), &MACHINE, None);
    assert_eq!(
        pref(&light, "layout.css.prefers-color-scheme.content-override"),
        Some(&json!(1))
    );
    assert_eq!(pref(&light, "ui.systemUsesDarkTheme"), Some(&json!(0)));
    // Common either way: nothing to tell the person.
    assert!(codes(&light).is_empty() && codes(&dark).is_empty());
}

#[path = "resolve_system_tests.rs"]
mod system;
