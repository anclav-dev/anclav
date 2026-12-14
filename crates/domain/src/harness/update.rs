//! Which installed harnesses an automatic update moves (ADR 0011): those whose
//! catalog version is newer than the one in the machine, and none a session runs
//! from. A version whose order cannot be told is left alone: an automatic update
//! never goes back and never guesses.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use super::Harness;

/// Where the guest agent keeps each harness: `<HARNESS_ROOT>/<id>/<version>`.
pub const HARNESS_ROOT: &str = "/opt/harness";

/// The order of two version strings as the vendors write them ("2.1.337",
/// "2026.12.04-3564be9"): the leading dotted numbers, compared as numbers
/// ("1.0" is "1.0.0"). With equal numbers, anything after them must be equal
/// too; otherwise (a build hash, a pre-release) and for a version that does not
/// start with a number the order is unknown.
pub fn version_order(a: &str, b: &str) -> Option<Ordering> {
    let (a_numbers, a_rest) = numbers(a)?;
    let (b_numbers, b_rest) = numbers(b)?;
    let len = a_numbers.len().max(b_numbers.len());
    let at = |n: &[u64], i: usize| n.get(i).copied().unwrap_or(0);
    match (0..len)
        .map(|i| at(&a_numbers, i).cmp(&at(&b_numbers, i)))
        .find(|o| o.is_ne())
    {
        Some(order) => Some(order),
        None if a_rest == b_rest => Some(Ordering::Equal),
        None => None,
    }
}

/// The leading `1.2.3` of a version as numbers, and what follows it.
fn numbers(v: &str) -> Option<(Vec<u64>, &str)> {
    let end = v
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(v.len());
    let (head, rest) = v.split_at(end);
    let numbers = head
        .split('.')
        .map(|part| part.parse::<u64>().ok())
        .collect::<Option<Vec<_>>>()?;
    Some((numbers, rest))
}

impl Harness {
    /// The catalog has a newer version than `installed`.
    pub fn newer_than(self, installed: &str) -> bool {
        version_order(self.package().version, installed) == Some(Ordering::Greater)
    }

    /// The host its catalog version downloads from.
    pub fn download_host(self) -> &'static str {
        let url = self.package().artifact.url;
        let rest = url.strip_prefix("https://").unwrap_or(url);
        rest.split(['/', ':']).next().unwrap_or(rest)
    }
}

/// The installed harnesses (with their versions) the catalog has a newer
/// version of.
pub fn due_updates(installed: &BTreeMap<Harness, String>) -> Vec<Harness> {
    installed
        .iter()
        .filter(|(h, v)| h.newer_than(v))
        .map(|(h, _)| *h)
        .collect()
}

/// A script for the user's shell that prints, one per line, the ids of the
/// harnesses a process of the user runs from (its program is in the harness's
/// folder). Every tool of the catalog is a program in its folder (Cursor's
/// brings its own Node), and the user can read only the user's own processes,
/// which are the sessions'.
pub fn in_use_script() -> String {
    format!(
        "for p in /proc/[0-9]*; do readlink \"$p/exe\"; done 2>/dev/null \
         | sed -n 's#^{HARNESS_ROOT}/\\([a-z0-9._-]*\\)/.*#\\1#p' | sort -u\n"
    )
}

/// The harnesses a run of [`in_use_script`] named.
pub fn parse_in_use(out: &str) -> BTreeSet<Harness> {
    out.lines().filter_map(|l| Harness::from_id(l.trim())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_their_numbers() {
        assert_eq!(version_order("2.1.337", "2.1.300"), Some(Ordering::Greater));
        assert_eq!(version_order("0.174.0", "0.99.9"), Some(Ordering::Greater));
        assert_eq!(version_order("1.0", "1.0.0"), Some(Ordering::Equal));
        assert_eq!(version_order("1.5.26", "1.10.0"), Some(Ordering::Less));
        assert_eq!(
            version_order("2026.12.04-3564be9", "2026.11.30-0aa11bb"),
            Some(Ordering::Greater)
        );
    }

    #[test]
    fn an_order_that_cannot_be_told_is_unknown() {
        assert_eq!(version_order("2026.12.04-3564be9", "2026.12.04-0aa11bb"), None);
        assert_eq!(version_order("1.0.0-beta", "1.0.0"), None);
        assert_eq!(version_order("latest", "1.0.0"), None);
        assert_eq!(version_order("", "1.0.0"), None);
        assert_eq!(version_order("1..2", "1.0.2"), None);
        assert_eq!(version_order("99999999999999999999999", "1"), None);
    }

    #[test]
    fn only_harnesses_the_catalog_has_newer_are_due() {
        let installed = BTreeMap::from([
            (Harness::ClaudeCode, "2.1.300".to_owned()),
            (Harness::Codex, Harness::Codex.package().version.to_owned()),
            (Harness::OpenCode, "99.0.0".to_owned()),
            (Harness::Kimi, "custom".to_owned()),
        ]);
        assert_eq!(due_updates(&installed), vec![Harness::ClaudeCode]);
        assert!(due_updates(&BTreeMap::new()).is_empty(), "nothing installed");
    }

    #[test]
    fn each_harness_downloads_from_a_plain_host() {
        assert_eq!(Harness::ClaudeCode.download_host(), "downloads.claude.ai");
        assert_eq!(Harness::Codex.download_host(), "github.com");
        for h in Harness::ALL {
            let host = h.download_host();
            assert!(host.contains('.') && !host.contains(['/', ':']), "{host}");
        }
    }

    #[test]
    fn the_programs_in_a_harness_folder_say_it_is_in_use() {
        let script = in_use_script();
        assert!(script.contains("readlink \"$p/exe\""), "{script}");
        assert!(script.contains("s#^/opt/harness/"), "{script}");
        let found = parse_in_use("claude-code\nnoise\ncursor\n");
        assert_eq!(found, BTreeSet::from([Harness::ClaudeCode, Harness::Cursor]));
    }
}
