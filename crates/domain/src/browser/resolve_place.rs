//! Place resolution for [`BrowserPersona`] (ADR 0013): languages, time zone,
//! geolocation (custom or auto-derived from the exit country with deterministic
//! ±10 km jitter and Ask permission), and WebRTC exit IP exposure.

use std::net::IpAddr;

use serde_json::json;

use crate::device::Device;
use crate::exit_address::ExitAddress;
use crate::names::Timezone;

use super::persona::BrowserPersona;
use super::place::{
    jitter_place, place_for_country, primary_locale_for_country, primary_timezone_for_country,
};
use super::resolve::{BrowserSetting, Finding, Resolution, warn};
use super::settings::{LanguageTag, Languages, Setting, WebRtc};
use super::tables::{nearest_country, zone_place};

/// A position from Wi-Fi is this many metres wide at least, plus a part drawn
/// from the seed up to [`ACCURACY_SPREAD_M`].
const ACCURACY_MIN_M: u64 = 20;
const ACCURACY_SPREAD_M: u64 = 80;

impl BrowserPersona {
    /// Languages, time zone, geolocation and WebRTC exit address: derived
    /// consistently from the persona, the machine's device, and the exit.
    pub(super) fn place(&self, device: &Device, exit: Option<&ExitAddress>, r: &mut Resolution) {
        let (exit_country, exit_timezone, exit_coords) = match exit {
            Some(ExitAddress::Found {
                country,
                timezone,
                coords,
                ..
            }) => {
                let tz = timezone
                    .as_deref()
                    .and_then(|z| Timezone::try_from(z).ok())
                    .filter(Timezone::is_known);
                let pt =
                    coords.map(|(lat, lon)| (f64::from(lat) / 1_000_000.0, f64::from(lon) / 1_000_000.0));
                (country.as_deref(), tz, pt)
            }
            _ => (None, None, None),
        };
        // When an exit is active, Auto timezone always follows the exit's exact
        // IANA timezone (falling back to the country's primary zone), even if
        // the VM's device timezone was set for a previous proxy.
        let zone_owned: String = match self.timezone() {
            Setting::Custom(tz) => tz.as_str().to_owned(),
            Setting::Auto => exit_timezone
                .or_else(|| exit_country.and_then(primary_timezone_for_country))
                .map_or_else(
                    || device.timezone.as_str().to_owned(),
                    |tz| tz.as_str().to_owned(),
                ),
        };
        let zone = zone_owned.as_str();
        let languages = match self.languages() {
            Setting::Custom(l) => l.clone(),
            Setting::Auto => exit_country.and_then(primary_locale_for_country).map_or_else(
                || Languages::of_locale(&device.locale),
                |loc| Languages::of_locale(&loc),
            ),
        };
        let tags = languages.tags();
        let (lang, region) = tags[0].parts();
        let c = &mut r.config;
        c.insert("navigator.language".into(), json!(tags[0].as_str()));
        c.insert(
            "navigator.languages".into(),
            json!(tags.iter().map(LanguageTag::as_str).collect::<Vec<_>>()),
        );
        c.insert("headers.Accept-Language".into(), json!(accept_language(tags)));
        c.insert("locale:language".into(), json!(lang));
        if let Some(region) = region {
            c.insert("locale:region".into(), json!(region));
        }
        c.insert("timezone".into(), json!(zone));
        let list: Vec<&str> = tags.iter().map(LanguageTag::as_str).collect();
        r.config.insert("locale:all".into(), json!(list.join(", ")));
        r.prefs.push(("intl.locale.requested", json!(tags[0].as_str())));
        let country = zone_place(zone).map(|(c, _)| c);
        if let Some(country) = country {
            let regions: Vec<&str> = tags.iter().filter_map(|t| t.parts().1).collect();
            if !regions.is_empty() && !regions.contains(&country) {
                r.findings.push(warn(
                    BrowserSetting::Languages,
                    Finding::LanguageZone {
                        zone: zone.to_owned(),
                        country: country.to_owned(),
                    },
                ));
            }
        }
        self.resolve_geo(zone, country, exit_country, exit_coords, r);
    }

    fn resolve_geo(
        &self,
        zone: &str,
        zone_country: Option<&str>,
        exit_country: Option<&str>,
        exit_coords: Option<(f64, f64)>,
        r: &mut Resolution,
    ) {
        // Nothing ever calls a network geolocation service.
        r.prefs.push(("geo.provider.network.url", json!("")));
        let accuracy = ACCURACY_MIN_M + self.seed() % ACCURACY_SPREAD_M;
        match self.geolocation() {
            Setting::Auto => {
                if self.auto_geo()
                    && let Some(base) =
                        exit_coords.or_else(|| exit_country.and_then(|cc| place_for_country(cc, zone)))
                {
                    let (lat, lon) = jitter_place(base, self.seed());
                    r.config.insert("geolocation:latitude".into(), json!(lat));
                    r.config.insert("geolocation:longitude".into(), json!(lon));
                    r.config.insert("geolocation:accuracy".into(), json!(accuracy));
                }
                // 0 = Ask (stock Firefox "prompt"): never silently granted and never
                // fingerprintable global "denied" (geo.provider.network.url is empty).
                r.prefs.push(("permissions.default.geo", json!(0)));
            }
            Setting::Custom(point) => {
                let (lat, lon) = point.degrees();
                r.config.insert("geolocation:latitude".into(), json!(lat));
                r.config.insert("geolocation:longitude".into(), json!(lon));
                r.config.insert("geolocation:accuracy".into(), json!(accuracy));
                // Allowed, as «Always allow» would: the permission and the
                // position agree (Camoufox's launcher does the same).
                r.prefs.push(("permissions.default.geo", json!(1)));
                if let (Some(zc), Some(at)) = (zone_country, nearest_country((lat, lon)))
                    && at != zc
                {
                    r.findings.push(warn(
                        BrowserSetting::Geolocation,
                        Finding::GeoZone {
                            zone: zone.to_owned(),
                            country: at.to_owned(),
                        },
                    ));
                }
            }
        }
    }

    /// Populates `webrtc:ipv4` / `webrtc:ipv6` from the exit's public IP plus
    /// a deterministic RFC1918 `webrtc:localipv4` and stock mDNS host-candidate
    /// prefs when WebRTC is on Auto, avoiding empty/missing ICE fingerprints.
    pub(super) fn resolve_webrtc(&self, exit: Option<&ExitAddress>, r: &mut Resolution) {
        match self.webrtc() {
            WebRtc::Off => {
                r.prefs.push(("media.peerconnection.enabled", json!(false)));
                r.findings.push(warn(BrowserSetting::WebRtc, Finding::WebRtcOff));
            }
            WebRtc::Auto => {
                r.prefs.push(("media.peerconnection.ice.no_host", json!(false)));
                r.prefs
                    .push(("media.peerconnection.ice.obfuscate_host_addresses", json!(true)));
                let local_octet = 10 + (self.seed() % 230);
                r.config.insert(
                    "webrtc:localipv4".into(),
                    json!(format!("192.168.1.{local_octet}")),
                );
                if let Some(ExitAddress::Found { ip, .. }) = exit {
                    match ip {
                        IpAddr::V4(v4) => {
                            r.config.insert("webrtc:ipv4".into(), json!(v4.to_string()));
                        }
                        IpAddr::V6(v6) => {
                            r.config.insert("webrtc:ipv6".into(), json!(v6.to_string()));
                        }
                    }
                }
            }
        }
    }
}

/// Firefox's `Accept-Language`: the first at 1, each next lower by 1/n, to
/// one decimal (rounded half up).
pub(super) fn accept_language(tags: &[LanguageTag]) -> String {
    let n = tags.len();
    tags.iter()
        .enumerate()
        .map(|(i, t)| {
            if i == 0 {
                t.as_str().to_owned()
            } else {
                let q10 = (20 * (n - i) + n) / (2 * n);
                format!("{};q=0.{q10}", t.as_str())
            }
        })
        .collect::<Vec<_>>()
        .join(",")
}
