//! Optional fields of an echo service's answer, checked before they are kept:
//! a timezone, a city, coordinates. What does not look right is dropped.

/// Validates a plausible IANA timezone identifier (e.g. `America/Los_Angeles` or `UTC`).
pub(super) fn valid_timezone(tz: &str) -> Option<String> {
    let trimmed = tz.trim();
    let ok = !trimmed.is_empty()
        && trimmed.len() <= 64
        && (trimmed == "UTC" || trimmed.contains('/'))
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'_' | b'-' | b'+'));
    ok.then(|| trimmed.to_owned())
}

#[allow(clippy::cast_possible_truncation, reason = "checked within ±180°")]
pub(super) fn parse_loc_coords(loc: &str) -> Option<(i32, i32)> {
    let (lat_s, lon_s) = loc.trim().split_once(',')?;
    let (lat, lon): (f64, f64) = (lat_s.trim().parse().ok()?, lon_s.trim().parse().ok()?);
    ((-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)).then(|| {
        (
            (lat * 1_000_000.0).round() as i32,
            (lon * 1_000_000.0).round() as i32,
        )
    })
}

/// The most characters a city name is kept with.
const CITY_MAX_CHARS: usize = 64;

/// A city's name as the service gives it (`ipinfo.io` `city`): trimmed, at
/// most [`CITY_MAX_CHARS`] characters, no control characters; it is shown to
/// the person as it is (through the page's `VisibleText`).
pub(super) fn valid_city(city: &str) -> Option<String> {
    let trimmed = city.trim();
    let ok = !trimmed.is_empty()
        && trimmed.chars().count() <= CITY_MAX_CHARS
        && !trimmed.chars().any(char::is_control);
    ok.then(|| trimmed.to_owned())
}
