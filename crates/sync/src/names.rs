//! Names as the Mac sees them, and the names of conflict copies.
//!
//! APFS ignores case and Unicode form: `.GIT`, `.vſcode` (long s), `hoo\u{212a}s`
//! (Kelvin sign) or a decomposed `é` name what `.git`, `.vscode`, `hooks` and `é`
//! name. Every comparison the sync makes goes through [`fold`]. Conflict copies are
//! `name.conflict-<side>-<UTC time>` next to the file, where the person looks.

use unicode_normalization::UnicodeNormalization;

/// The name APFS compares: full Unicode case folding between canonical
/// decompositions (Unicode's canonical caseless match), as tested on a real volume
/// (`tests/apfs_names.rs`).
pub fn fold(name: &str) -> String {
    if name.is_ascii() {
        return name.to_ascii_lowercase();
    }
    let decomposed: String = name.nfd().collect();
    caseless::default_case_fold_str(&decomposed).nfd().collect()
}

/// Whether a name holds a code point HFS+ leaves out when it compares names (git's
/// `next_hfs_char`): on such a volume `.g\u{200c}it` is `.git`. The guest's names
/// with one are not taken.
pub fn has_hfs_ignorable(name: &str) -> bool {
    name.chars().any(|c| {
        matches!(
            c,
            '\u{200c}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{206a}'..='\u{206f}' | '\u{feff}'
        )
    })
}

/// `n` > 1 tells apart copies made in the same second.
pub fn conflict_name(path: &str, side: &str, unix_s: i64, n: u32) -> String {
    let (year, month, day, hour, minute, second) = civil(unix_s);
    let suffix = if n > 1 { format!("-{n}") } else { String::new() };
    format!("{path}.conflict-{side}-{year:04}{month:02}{day:02}-{hour:02}{minute:02}{second:02}{suffix}")
}

/// Whether a name is a conflict copy, for the status count.
pub fn is_conflict_copy(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.contains(".conflict-host-") || name.contains(".conflict-guest-")
}

/// UTC date and time of a Unix time (Howard Hinnant's days-from-civil, inverted).
fn civil(unix_s: i64) -> (i64, i64, i64, i64, i64, i64) {
    let days = unix_s.div_euclid(86_400);
    let secs = unix_s.rem_euclid(86_400);
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day, secs / 3600, secs % 3600 / 60, secs % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_are_named_by_side_and_utc_time() {
        // 2026-12-08 15:30:12 UTC
        let t = 1_796_743_812;
        assert_eq!(
            conflict_name("src/a.rs", "guest", t, 1),
            "src/a.rs.conflict-guest-20261208-153012"
        );
        assert_eq!(
            conflict_name("a", "host", 0, 2),
            "a.conflict-host-19700101-000000-2"
        );
        assert!(is_conflict_copy("src/a.rs.conflict-guest-20261208-153012"));
        assert!(!is_conflict_copy("conflict-guest/a.rs"));
        assert_eq!(civil(951_782_400), (2000, 2, 29, 0, 0, 0));
    }

    #[test]
    fn folding_ignores_case_and_form() {
        for (a, b) in [
            (".vſcode", ".vscode"),
            ("hoo\u{212a}s", "hooks"),
            ("\u{1e9e}", "ss"),
            ("e\u{301}", "\u{e9}"),
            ("\u{3c2}", "\u{3a3}"),
        ] {
            assert_eq!(fold(a), fold(b), "{a:?} {b:?}");
        }
        assert_ne!(fold("\u{130}"), fold("i"));
        assert!(has_hfs_ignorable(".g\u{200c}it") && has_hfs_ignorable("\u{feff}x"));
        assert!(!has_hfs_ignorable(".git/é"));
    }
}
