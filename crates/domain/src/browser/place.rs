//! Country-to-place helpers for aligning a profile's time zone, locale and
//! auto-geolocation with its exit's country (ADR 0013). Pure over the
//! bundled `zone-places.txt`, `timezones.txt` and `locales.txt` tables.

use std::f64::consts::TAU;

use crate::names::{Locale, Timezone};

use super::tables::{Draw, zone_place};

/// `<zone> <country> <ISO 6709 place>` per line, sorted by zone.
const ZONE_PLACES: &str = include_str!("../zone-places.txt");

/// Maximum radial jitter applied to a zone's principal coordinates when
/// auto-deriving geolocation from an exit country (10 km).
pub const GEO_JITTER_MAX_KM: f64 = 10.0;
/// Mean kilometres per degree of latitude.
const KM_PER_DEG_LAT: f64 = 111.32;
/// Salt keeping the geolocation jitter draw independent of other persona draws.
const GEO_JITTER_SALT: u64 = 0x4745_4F4A_4954_5452;
/// Rounding factor for micro-degrees (6 decimal places, matching `GeoPoint`).
const MICRO: f64 = 1_000_000.0;

/// Primary IANA time zone for multi-zone countries (otherwise the first entry
/// in `zone-places.txt` is alphabetically earliest, e.g. `America/Adak` for US).
const PRIMARY_ZONES: &[(&str, &str)] = &[
    ("AQ", "Antarctica/McMurdo"),
    ("AR", "America/Argentina/Buenos_Aires"),
    ("AU", "Australia/Sydney"),
    ("BR", "America/Sao_Paulo"),
    ("CA", "America/Toronto"),
    ("CD", "Africa/Kinshasa"),
    ("CL", "America/Santiago"),
    ("CN", "Asia/Shanghai"),
    ("CY", "Asia/Nicosia"),
    ("DE", "Europe/Berlin"),
    ("EC", "America/Guayaquil"),
    ("ES", "Europe/Madrid"),
    ("FM", "Pacific/Pohnpei"),
    ("GL", "America/Nuuk"),
    ("ID", "Asia/Jakarta"),
    ("KI", "Pacific/Tarawa"),
    ("KZ", "Asia/Almaty"),
    ("MN", "Asia/Ulaanbaatar"),
    ("MX", "America/Mexico_City"),
    ("MY", "Asia/Kuala_Lumpur"),
    ("NZ", "Pacific/Auckland"),
    ("PF", "Pacific/Tahiti"),
    ("PT", "Europe/Lisbon"),
    ("RU", "Europe/Moscow"),
    ("UA", "Europe/Kyiv"),
    ("US", "America/New_York"),
    ("UZ", "Asia/Tashkent"),
];

/// Primary UTF-8 locale in the guest image for countries where the alphabetical
/// first locale in `locales.txt` is a minority language.
const PRIMARY_LOCALES: &[(&str, &str)] = &[
    ("AE", "ar_AE.UTF-8"),
    ("AR", "es_AR.UTF-8"),
    ("AT", "de_AT.UTF-8"),
    ("AU", "en_AU.UTF-8"),
    ("BE", "nl_BE.UTF-8"),
    ("BG", "bg_BG.UTF-8"),
    ("BR", "pt_BR.UTF-8"),
    ("CA", "en_CA.UTF-8"),
    ("CH", "de_CH.UTF-8"),
    ("CN", "zh_CN.UTF-8"),
    ("CZ", "cs_CZ.UTF-8"),
    ("DE", "de_DE.UTF-8"),
    ("DK", "da_DK.UTF-8"),
    ("EE", "et_EE.UTF-8"),
    ("EG", "ar_EG.UTF-8"),
    ("ES", "es_ES.UTF-8"),
    ("FI", "fi_FI.UTF-8"),
    ("FR", "fr_FR.UTF-8"),
    ("GB", "en_GB.UTF-8"),
    ("GR", "el_GR.UTF-8"),
    ("HK", "zh_HK.UTF-8"),
    ("HR", "hr_HR.UTF-8"),
    ("HU", "hu_HU.UTF-8"),
    ("ID", "id_ID.UTF-8"),
    ("IE", "en_IE.UTF-8"),
    ("IL", "he_IL.UTF-8"),
    ("IT", "it_IT.UTF-8"),
    ("JP", "ja_JP.UTF-8"),
    ("KR", "ko_KR.UTF-8"),
    ("KZ", "kk_KZ.UTF-8"),
    ("LT", "lt_LT.UTF-8"),
    ("LV", "lv_LV.UTF-8"),
    ("MX", "es_MX.UTF-8"),
    ("MY", "ms_MY.UTF-8"),
    ("NL", "nl_NL.UTF-8"),
    ("NO", "nb_NO.UTF-8"),
    ("NZ", "en_NZ.UTF-8"),
    ("PH", "en_PH.UTF-8"),
    ("PL", "pl_PL.UTF-8"),
    ("PT", "pt_PT.UTF-8"),
    ("RO", "ro_RO.UTF-8"),
    ("RU", "ru_RU.UTF-8"),
    ("SA", "ar_SA.UTF-8"),
    ("SE", "sv_SE.UTF-8"),
    ("SG", "en_SG.UTF-8"),
    ("SI", "sl_SI.UTF-8"),
    ("SK", "sk_SK.UTF-8"),
    ("TH", "th_TH.UTF-8"),
    ("TR", "tr_TR.UTF-8"),
    ("TW", "zh_TW.UTF-8"),
    ("UA", "uk_UA.UTF-8"),
    ("US", "en_US.UTF-8"),
    ("ZA", "en_ZA.UTF-8"),
];

/// Primary time zone for an ISO 3166 alpha-2 country code (`"DE"` → `Europe/Berlin`).
/// Only returns zones the guest image actually ships.
pub fn primary_timezone_for_country(country: &str) -> Option<Timezone> {
    let cc = country.trim().to_ascii_uppercase();
    if cc.len() != 2 {
        return None;
    }
    if let Some((_, zone)) = PRIMARY_ZONES.iter().find(|(c, _)| *c == cc)
        && let Ok(tz) = Timezone::try_from(*zone)
        && tz.is_known()
    {
        return Some(tz);
    }
    ZONE_PLACES.lines().find_map(|line| {
        let mut parts = line.split(' ');
        let zone = parts.next()?;
        let line_cc = parts.next()?;
        if line_cc == cc {
            Timezone::try_from(zone).ok().filter(Timezone::is_known)
        } else {
            None
        }
    })
}

/// Primary UTF-8 locale the guest image ships for an ISO 3166 alpha-2 country
/// code (`"DE"` → `de_DE.UTF-8`). Falls back to `C.UTF-8` when the image has no
/// UTF-8 locale for that country so languages never contradict the time zone.
pub fn primary_locale_for_country(country: &str) -> Option<Locale> {
    let cc = country.trim().to_ascii_uppercase();
    if cc.len() != 2 {
        return None;
    }
    if let Some((_, loc)) = PRIMARY_LOCALES.iter().find(|(c, _)| *c == cc)
        && let Ok(locale) = Locale::try_from(*loc)
        && locale.is_known()
    {
        return Some(locale);
    }
    let suffix = format!("_{cc}.UTF-8");
    let english = format!("en{suffix}");
    if let Ok(locale) = Locale::try_from(english)
        && locale.is_known()
    {
        return Some(locale);
    }
    let lower = cc.to_ascii_lowercase();
    let same = format!("{lower}{suffix}");
    if let Ok(locale) = Locale::try_from(same)
        && locale.is_known()
    {
        return Some(locale);
    }
    if let Some(found) = Locale::known()
        .find(|l| l.ends_with(&suffix))
        .and_then(|l| Locale::try_from(l).ok())
    {
        return Some(found);
    }
    Locale::try_from("C.UTF-8").ok().filter(Locale::is_known)
}

/// Principal coordinates (lat, lon) for `country`: prefers `zone` if it belongs
/// to `country`, otherwise uses the country's primary zone from `zone-places.txt`.
pub fn place_for_country(country: &str, zone: &str) -> Option<(f64, f64)> {
    let cc = country.trim().to_ascii_uppercase();
    if let Some((zone_cc, coords)) = zone_place(zone)
        && zone_cc == cc
    {
        return Some(coords);
    }
    let primary = primary_timezone_for_country(&cc)?;
    zone_place(primary.as_str()).map(|(_, coords)| coords)
}

/// Deterministic ±10 km jitter around `base` derived from `seed`, uniformly
/// distributed over a disk of radius [`GEO_JITTER_MAX_KM`].
pub fn jitter_place(base: (f64, f64), seed: u64) -> (f64, f64) {
    let mut draw = Draw::new(seed, GEO_JITTER_SALT);
    let theta = draw.unit() * TAU;
    let dist_km = draw.unit().sqrt() * GEO_JITTER_MAX_KM;
    let d_lat = (dist_km * theta.cos()) / KM_PER_DEG_LAT;
    let cos_lat = base.0.to_radians().cos().abs().max(0.01);
    let d_lon = (dist_km * theta.sin()) / (KM_PER_DEG_LAT * cos_lat);
    let lat = (base.0 + d_lat).clamp(-89.9, 89.9);
    let lon = (base.1 + d_lon).clamp(-180.0, 180.0);
    ((lat * MICRO).round() / MICRO, (lon * MICRO).round() / MICRO)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browser::tables::distance_km;

    #[test]
    fn every_primary_zone_and_locale_is_known_in_the_guest_image() {
        for &(cc, zone) in PRIMARY_ZONES {
            let tz = primary_timezone_for_country(cc).unwrap();
            assert_eq!(tz.as_str(), zone);
            assert!(tz.is_known(), "{cc} -> {zone}");
            assert_eq!(zone_place(zone).map(|(c, _)| c), Some(cc));
        }
        for &(cc, loc) in PRIMARY_LOCALES {
            let locale = primary_locale_for_country(cc).unwrap();
            assert_eq!(locale.as_str(), loc);
            assert!(locale.is_known(), "{cc} -> {loc}");
        }
        assert_eq!(
            primary_timezone_for_country("gb").unwrap().as_str(),
            "Europe/London"
        );
        assert_eq!(
            primary_timezone_for_country("NL").unwrap().as_str(),
            "Europe/Amsterdam"
        );
        assert_eq!(primary_locale_for_country("NL").unwrap().as_str(), "nl_NL.UTF-8");
        assert!(primary_timezone_for_country("ZZ").is_none());
    }

    #[test]
    fn jitter_is_deterministic_differs_across_seeds_and_stays_within_ten_km() {
        let berlin = place_for_country("DE", "UTC").unwrap();
        let a = jitter_place(berlin, 42);
        let b = jitter_place(berlin, 42);
        let c = jitter_place(berlin, 43);
        assert_eq!(a, b);
        assert_ne!(a, c);
        for seed in 0..200 {
            let p = jitter_place(berlin, seed);
            let km = distance_km(berlin, p);
            assert!(km <= GEO_JITTER_MAX_KM + 0.1, "seed {seed}: {km} km");
        }
        // When the zone already belongs to the exit country, its own place is used.
        let la = place_for_country("US", "America/Los_Angeles").unwrap();
        let ny = place_for_country("US", "UTC").unwrap();
        assert!(distance_km(la, ny) > 3000.0);
    }
}
