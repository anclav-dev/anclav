//! Which cage this computer gives.

#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use super::*;

#[test]
fn a_cage_is_written_in_lowercase() {
    for (cage, word) in [
        (Cage::Seatbelt, "\"seatbelt\""),
        (Cage::Bubblewrap, "\"bubblewrap\""),
        (Cage::None, "\"none\""),
    ] {
        assert_eq!(serde_json::to_string(&cage).unwrap(), word);
        assert_eq!(serde_json::from_str::<Cage>(word).unwrap(), cage);
    }
}

#[test]
fn bubblewrap_is_looked_for_only_at_fixed_places() {
    assert!(BWRAP_PATHS.iter().all(|p| Path::new(p).is_absolute()));
    if let Some(found) = find_bwrap() {
        assert!(BWRAP_PATHS.iter().any(|p| Path::new(p) == found));
    }
}

#[test]
fn each_system_gets_only_its_own_cage() {
    let cage = detect_cage();
    if cfg!(target_os = "macos") {
        assert_ne!(cage, Cage::Bubblewrap);
    } else {
        assert_ne!(cage, Cage::Seatbelt);
        if find_bwrap().is_none() {
            assert_eq!(cage, Cage::None);
        }
    }
}
