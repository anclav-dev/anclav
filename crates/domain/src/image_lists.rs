//! The time zones and languages the guest image has, one per line, sorted: the
//! image's build writes both (`image/builder/build-system.sh`), so a device never
//! names one the guest lacks. A machine applies only these, and the app offers
//! only these.

use crate::names::{Locale, Timezone};

/// The database's names (`tzdata.zi`) the image has a file for, without
/// `Factory` (a placeholder, not a place). Debian ships the old aliases
/// (US/Pacific) apart, in tzdata-legacy, which the image does not have.
const ZONES: &str = include_str!("timezones.txt");
/// The image's UTF-8 locales (`/usr/share/i18n/SUPPORTED`) a device can take,
/// and `C.UTF-8`.
const LOCALES: &str = include_str!("locales.txt");

impl Timezone {
    /// Every zone the guest has.
    pub fn known() -> impl Iterator<Item = &'static str> {
        ZONES.lines()
    }

    /// Whether the guest has this zone: «Mars/Phobos» is well formed but names
    /// no zone, «US/Pacific» an alias the image does not ship; a guest could
    /// apply neither.
    pub fn is_known(&self) -> bool {
        Self::known().any(|z| z == self.as_str())
    }
}

impl Locale {
    /// Every language setting the guest has.
    pub fn known() -> impl Iterator<Item = &'static str> {
        LOCALES.lines()
    }

    /// Whether the guest has this language setting.
    pub fn is_known(&self) -> bool {
        Self::known().any(|l| l == self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lists_are_sorted_well_formed_and_hold_only_places_and_languages() {
        for list in [ZONES, LOCALES] {
            let lines: Vec<&str> = list.lines().collect();
            assert!(lines.windows(2).all(|w| w[0] < w[1]), "sorted, no repeats");
        }
        assert!(Timezone::known().all(|z| Timezone::try_from(z.to_owned()).is_ok()));
        assert!(Locale::known().all(|l| Locale::try_from(l.to_owned()).is_ok()));
        assert!(!Timezone::known().any(|z| z == "Factory"));
        for zone in ["Europe/Moscow", "UTC", "America/Argentina/Buenos_Aires"] {
            assert!(Timezone::known().any(|z| z == zone), "{zone}");
        }
        for locale in ["ru_RU.UTF-8", "en_US.UTF-8", "C.UTF-8"] {
            assert!(Locale::known().any(|l| l == locale), "{locale}");
        }
    }
}
