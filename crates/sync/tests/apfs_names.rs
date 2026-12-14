//! `names::fold` against the Mac's own volume: two names fold the same exactly when
//! APFS opens one by the other. Skipped on a case-sensitive volume.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

use std::fs;

use anclav_sync::names::{fold, has_hfs_ignorable};

/// Pairs that differ in case, Unicode form or by a compatibility character.
const PAIRS: &[(&str, &str)] = &[
    ("\u{17f}", "s"),       // long s
    ("\u{212a}", "k"),      // Kelvin sign
    ("\u{1e9e}", "\u{df}"), // capital and small sharp s
    ("\u{df}", "ss"),       // sharp s folds to two letters
    ("\u{fb00}", "ff"),     // ligature
    ("\u{fb05}", "st"),     // long s t ligature
    ("e\u{301}", "\u{e9}"), // decomposed and composed é
    ("\u{212b}", "\u{e5}"), // Angstrom sign
    ("\u{3c2}", "\u{3c3}"), // final and plain sigma
    ("\u{3a3}", "\u{3c3}"),
    ("\u{130}", "i\u{307}"), // dotted capital I
    ("\u{130}", "i"),
    ("I", "\u{131}"),       // dotless i
    ("\u{1c5}", "\u{1c6}"), // title-case digraph
    ("\u{149}", "\u{2bc}n"),
    ("\u{1f88}", "\u{1f00}\u{3b9}"), // Greek with ypogegrammeni
    ("\u{b5}", "\u{3bc}"),           // micro sign
    ("\u{345}", "\u{3b9}"),
    ("\u{1fbe}", "\u{3b9}"),
    ("\u{1e9b}", "\u{1e61}"),
    ("\u{200c}x", "x"), // HFS+ ignores these; APFS does not
    ("\u{feff}x", "x"),
];

#[test]
fn folding_is_what_apfs_compares() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("A"), "").unwrap();
    if !dir.path().join("a").exists() {
        eprintln!("case-sensitive volume: nothing to compare");
        return;
    }
    for (a, b) in PAIRS {
        let file = dir.path().join(format!("t{a}"));
        fs::write(&file, "").unwrap();
        let same = dir.path().join(format!("t{b}")).exists();
        fs::remove_file(&file).unwrap();
        assert_eq!(fold(a) == fold(b), same, "{a:?} {b:?}: APFS says same = {same}");
    }
    // What APFS keeps apart but HFS+ does not is refused from the guest instead.
    assert!(has_hfs_ignorable("\u{200c}x") && has_hfs_ignorable("\u{feff}x"));
}
