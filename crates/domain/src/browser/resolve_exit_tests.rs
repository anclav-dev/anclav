//! Tests for exit-aware persona resolution (WebRTC exit IPv4, auto-geo jitter +
//! Ask permission, Auto timezone/locale alignment on UTC device), honest Linux
//! no-noise, uBlock & addon directories, and `matched_device`.

use std::net::{IpAddr, Ipv4Addr};

use rand::SeedableRng;
use rand::rngs::StdRng;
use serde_json::json;

use super::*;
use crate::browser::addons::{AddonId, BROWSER_ADDONS_DIR, BUNDLED_UBLOCK_DIR, BrowserAddon};
use crate::browser::persona::BrowserChange;
use crate::browser::place::{GEO_JITTER_MAX_KM, place_for_country};
use crate::browser::settings::{BrowserOs, GeoPoint, NoisePreset, WebRtc};
use crate::browser::tables::distance_km;
use crate::exit_address::ExitAddress;
use crate::names::{Locale, Timezone};

const MACHINE: Resources = Resources {
    cores: 4,
    memory_mib: 4096,
    disk_mib: 65536,
};

fn utc_device() -> Device {
    Device::generate(&mut StdRng::seed_from_u64(10), "")
}

fn de_exit() -> ExitAddress {
    ExitAddress::Found {
        ip: IpAddr::V4(Ipv4Addr::new(198, 51, 100, 42)),
        country: Some("DE".into()),
        city: None,
        timezone: None,
        coords: None,
    }
}

fn pref<'a>(r: &'a Resolution, name: &str) -> Option<&'a Value> {
    r.prefs.iter().find(|(n, _)| *n == name).map(|(_, v)| v)
}

#[test]
fn exit_address_populates_webrtc_ipv4_and_jittered_auto_geo_with_ask() {
    let p = BrowserPersona::new((1920, 1080), 99).unwrap();
    let exit = de_exit();
    let r = p.resolve(&utc_device(), &MACHINE, Some(&exit));
    assert_eq!(r.config["webrtc:ipv4"], "198.51.100.42");
    assert!(
        r.config["webrtc:localipv4"]
            .as_str()
            .is_some_and(|s| s.starts_with("192.168.1."))
    );
    assert_eq!(pref(&r, "media.peerconnection.ice.no_host"), Some(&json!(false)));
    assert_eq!(
        pref(&r, "media.peerconnection.ice.obfuscate_host_addresses"),
        Some(&json!(true))
    );
    assert_eq!(pref(&r, "network.trr.mode"), Some(&json!(5)));
    assert_eq!(
        pref(&r, "javascript.options.mem.high_water_mark"),
        Some(&json!(256))
    );
    assert_eq!(pref(&r, "dom.ipc.processCount.webIsolated"), Some(&json!(2)));
    // Auto timezone + locale align with exit country when device is default UTC.
    assert_eq!(r.config["timezone"], "Europe/Berlin");
    assert_eq!(r.config["navigator.language"], "de-DE");
    // Auto geolocation derives coordinates near Berlin within 10 km with Ask (0).
    let lat = r.config["geolocation:latitude"].as_f64().unwrap();
    let lon = r.config["geolocation:longitude"].as_f64().unwrap();
    let berlin = place_for_country("DE", "Europe/Berlin").unwrap();
    assert!(distance_km(berlin, (lat, lon)) <= GEO_JITTER_MAX_KM + 0.1);
    assert_eq!(pref(&r, "permissions.default.geo"), Some(&json!(0)));
    assert!(r.findings.is_empty(), "{:?}", r.findings);

    // Turning auto_geo off omits coordinates while keeping stock prompt (0).
    let no_geo = p.changed(BrowserChange::AutoGeo(false)).unwrap();
    let r2 = no_geo.resolve(&utc_device(), &MACHINE, Some(&exit));
    assert!(r2.config.get("geolocation:latitude").is_none());
    assert_eq!(pref(&r2, "permissions.default.geo"), Some(&json!(0)));

    // Exact exit timezone and coords override a stale non-UTC device timezone (e.g. switching proxy).
    let mut berlin_dev = utc_device();
    berlin_dev.timezone = Timezone::try_from("Europe/Berlin").unwrap();
    berlin_dev.locale = Locale::try_from("de_DE.UTF-8").unwrap();
    let la_exit = ExitAddress::Found {
        ip: IpAddr::V4(Ipv4Addr::new(198, 51, 100, 77)),
        country: Some("US".into()),
        city: None,
        timezone: Some("America/Los_Angeles".into()),
        coords: Some((34_052_200, -118_243_700)),
    };
    let r_la = p.resolve(&berlin_dev, &MACHINE, Some(&la_exit));
    assert_eq!(r_la.config["timezone"], "America/Los_Angeles");
    assert_eq!(r_la.config["navigator.language"], "en-US");
    let la_lat = r_la.config["geolocation:latitude"].as_f64().unwrap();
    let la_lon = r_la.config["geolocation:longitude"].as_f64().unwrap();
    assert!(distance_km((34.0522, -118.2437), (la_lat, la_lon)) <= GEO_JITTER_MAX_KM + 0.1);
    assert!(r_la.findings.is_empty(), "{:?}", r_la.findings);

    // WebRTC Off never writes webrtc:ipv4 or webrtc:localipv4.
    let no_rtc = p.changed(BrowserChange::WebRtc(WebRtc::Off)).unwrap();
    let r3 = no_rtc.resolve(&utc_device(), &MACHINE, Some(&exit));
    assert!(r3.config.get("webrtc:ipv4").is_none());
    assert!(r3.config.get("webrtc:localipv4").is_none());
    assert_eq!(pref(&r3, "media.peerconnection.enabled"), Some(&json!(false)));
}

#[test]
fn default_no_noise_omits_seeds_without_warnings_while_partial_noise_warns() {
    let mut d = utc_device();
    d.timezone = Timezone::try_from("Europe/Berlin").unwrap();
    d.locale = Locale::try_from("de_DE.UTF-8").unwrap();
    let p = BrowserPersona::new((1920, 1080), 7).unwrap();
    assert_eq!(p.noise(), Noise::OFF);
    let r = p.resolve(&d, &MACHINE, None);
    assert!(r.config.get("canvas:seed").is_none());
    assert!(r.config.get("audio:seed").is_none());
    assert!(r.config.get("fonts:spacing_seed").is_none());
    assert!(r.findings.is_empty(), "default Noise::OFF has 0 warnings");

    let partial = p.changed(BrowserChange::Audio(true)).unwrap();
    let rp = partial.resolve(&d, &MACHINE, None);
    assert!(rp.findings.iter().any(|f| f.finding == Finding::NoiseOff));

    let std = p
        .changed(BrowserChange::NoisePreset(NoisePreset::Standard))
        .unwrap();
    let rs = std.resolve(&d, &MACHINE, None);
    assert!(rs.config.get("canvas:seed").is_some());
    assert!(rs.config.get("audio:seed").is_some());
    assert!(rs.config.get("fonts:spacing_seed").is_some());
    assert!(rs.findings.is_empty());
}

#[test]
fn ublock_is_off_by_default_and_enabled_addons_appear_in_camou_config() {
    let d = utc_device();
    let mut p = BrowserPersona::new((1920, 1080), 1).unwrap();
    assert!(!p.ublock_enabled());
    let r0 = p.resolve(&d, &MACHINE, None);
    assert_eq!(r0.config["addons"], json!([]));

    p = p.changed(BrowserChange::Ublock(true)).unwrap();
    p.add_addon(BrowserAddon {
        id: AddonId::try_from("dark-reader").unwrap(),
        name: "Dark Reader".into(),
        version: "4.9.0".into(),
        sha256: "a".repeat(64),
        enabled: true,
    })
    .unwrap();
    p.add_addon(BrowserAddon {
        id: AddonId::try_from("disabled-ext").unwrap(),
        name: "Disabled".into(),
        version: "1.0.0".into(),
        sha256: "b".repeat(64),
        enabled: false,
    })
    .unwrap();
    let r1 = p.resolve(&d, &MACHINE, None);
    let expected_user_dir = format!("/home/{}/{BROWSER_ADDONS_DIR}/dark-reader", d.user.as_str());
    assert_eq!(
        r1.config["addons"],
        json!([BUNDLED_UBLOCK_DIR, expected_user_dir])
    );
}

#[test]
fn matched_device_resets_overrides_and_produces_zero_findings() {
    let mut d = utc_device();
    d.timezone = Timezone::try_from("Europe/Berlin").unwrap();
    d.locale = Locale::try_from("de_DE.UTF-8").unwrap();
    let messy = BrowserPersona::new((1440, 900), 1)
        .unwrap()
        .changed(BrowserChange::Os(Setting::Custom(BrowserOs::MacOs)))
        .unwrap()
        .changed(BrowserChange::WebRtc(WebRtc::Off))
        .unwrap()
        .changed(BrowserChange::Geolocation(Setting::Custom(
            GeoPoint::new(35.68, 139.76).unwrap(),
        )))
        .unwrap()
        .changed(BrowserChange::Cores(Setting::Custom(3)))
        .unwrap();
    let matched = messy.matched_device(&mut StdRng::seed_from_u64(5));
    assert_eq!(matched.os(), BrowserOs::Linux);
    assert_eq!(matched.webrtc(), WebRtc::Auto);
    assert_eq!(matched.geolocation(), &Setting::Auto);
    let r = matched.resolve(&d, &MACHINE, Some(&de_exit()));
    assert!(r.findings.is_empty(), "{:?}", r.findings);
}
