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
    let suffix = if n > 1 { format!("-{n}") } else { String::new() };
    format!("{path}.conflict-{side}-{}{suffix}", utc_stamp(unix_s))
}

/// A Unix time as `yyyymmdd-hhmmss` in UTC: such names sort by time.
pub fn utc_stamp(unix_s: i64) -> String {
    let dt = anclav_domain::UtcDateTime::from_unix_secs(unix_s);
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        dt.year, dt.month, dt.day, dt.hour, dt.minute, dt.second
    )
}

/// Whether a name is a conflict copy, for the status count.
pub fn is_conflict_copy(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.contains(".conflict-host-") || name.contains(".conflict-guest-")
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
        assert_eq!(utc_stamp(951_782_400), "20000229-000000");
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
