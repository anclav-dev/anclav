//! Whether a server's remote part is the one this app carries (ADR 0019): a
//! machine there runs the part's VMM, so a part from another release speaks
//! another control protocol and lacks (or has) fixes the app expects.

use std::cmp::Ordering;

use crate::server_part::PartVersion;

/// How the part in place on a server stands to the one this app carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartSkew {
    /// The same build.
    Same,
    /// From an older release, or another build of this one: the app updates it.
    Older,
    /// From a newer release: this app is the one to update.
    Newer,
}

/// Compares the part `installed` on a server with the one this app `carries`.
/// Versions are `<major>.<minor>.<patch>+<commit>`: releases are ordered by
/// their numbers; two builds of one release with other commits differ, and the
/// app's own build is the one to have.
pub fn part_skew(installed: &PartVersion, carried: &PartVersion) -> PartSkew {
    if installed == carried {
        return PartSkew::Same;
    }
    match (release(installed), release(carried)) {
        (Some(there), Some(here)) if there.cmp(&here) == Ordering::Greater => PartSkew::Newer,
        _ => PartSkew::Older,
    }
}

/// The release numbers of `version`, when it has them.
fn release(version: &PartVersion) -> Option<[u64; 3]> {
    let numbers = version.as_str().split(['+', '-']).next()?;
    let mut parts = numbers.split('.').map(|n| n.parse::<u64>().ok());
    let release = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(release)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> PartVersion {
        PartVersion::try_from(s).unwrap()
    }

    #[test]
    fn a_part_from_another_release_or_build_is_told_apart() {
        let app = v("0.3.7+abc1234567");
        assert_eq!(part_skew(&v("0.3.7+abc1234567"), &app), PartSkew::Same);
        assert_eq!(part_skew(&v("0.3.5+0123456789"), &app), PartSkew::Older);
        assert_eq!(part_skew(&v("0.3.7+fff0000000"), &app), PartSkew::Older);
        assert_eq!(part_skew(&v("0.3.10+fff0000000"), &app), PartSkew::Newer);
        assert_eq!(part_skew(&v("1.0.0+fff0000000"), &app), PartSkew::Newer);
        assert_eq!(part_skew(&v("0.2.99"), &app), PartSkew::Older);
        // A version that is not numbers is never taken for a newer one.
        assert_eq!(part_skew(&v("dev"), &app), PartSkew::Older);
        assert_eq!(part_skew(&v("0.3.7.1+x"), &app), PartSkew::Older);
    }
}
