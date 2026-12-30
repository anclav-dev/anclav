//! How a project's sync stands, as the VMM reports it and the app shows it.

use serde::{Deserialize, Serialize};

use crate::{Failure, Fault, is_hidden};

/// The paths of each kind a status carries. A status passes through a file, the
/// control socket, the app's events and the page on every change, so a long list
/// is cut to this; the whole one is asked for when the person wants to see it.
pub const REPORT_PATHS: usize = 20;

/// How a project's sync stands, in parts: the VMM reports it, the app shows it
/// (`anclav project list` prints the one-line form).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncReport {
    /// Changes still to make (0: in sync).
    pub pending: usize,
    /// Files both sides agree on.
    pub files: usize,
    /// Conflict copies, relative to the project's folder (kept on both sides).
    pub conflicts: Vec<String>,
    /// How many conflict copies there are; `conflicts` may list only some (see
    /// [`SyncReport::capped`]). 0 from a reporter that lists them all.
    #[serde(default)]
    pub conflict_count: usize,
    /// Files kept on the host because their content names its home folder.
    pub held_back: Vec<String>,
    /// How many files are held back; `held_back` may list only some.
    #[serde(default)]
    pub held_back_count: usize,
    /// The machine's own versions of files only the host gives (git config,
    /// hooks): they stay in the machine, the host has none to show.
    #[serde(default)]
    pub guest_kept: Vec<String>,
    /// How many there are; `guest_kept` may list only some.
    #[serde(default)]
    pub guest_kept_count: usize,
    /// Paths left out: unreadable, or links that point out of the project.
    pub not_synced: usize,
    /// Deliberate link exclusions included in `not_synced`.
    /// Older reports cannot distinguish these from read failures.
    #[serde(default)]
    pub external_links: usize,
    /// Guest changes to files tools on the Mac run unasked: they wait for the
    /// person to look at them and accept that version.
    #[serde(default)]
    pub to_review: Vec<ToReview>,
    /// How many files wait for review; `to_review` may list only some.
    #[serde(default)]
    pub review_count: usize,
    /// Hooks the Mac's git runs on this project (they may run files the guest
    /// changed).
    #[serde(default)]
    pub mac_hooks: Vec<String>,
    /// Guest changes to files that come from the host only (editor settings),
    /// undone: the host's version went back.
    #[serde(default)]
    pub put_back: usize,
    /// Why the sync does not run as it should, in the log's English.
    pub error: Option<String>,
    /// The same as a code the app words; none from a VMM too old to give one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fault: Option<Fault>,
}

impl SyncReport {
    /// Why the sync does not run as it should, if it does not.
    pub fn failure(&self) -> Option<Failure> {
        Failure::of(self.fault.clone(), self.error.clone())
    }

    /// All conflict copies, listed or not.
    pub fn conflicts_total(&self) -> usize {
        self.conflict_count.max(self.conflicts.len())
    }

    /// All files held back, listed or not.
    pub fn held_back_total(&self) -> usize {
        self.held_back_count.max(self.held_back.len())
    }

    /// All the machine's own versions kept there, listed or not.
    pub fn guest_kept_total(&self) -> usize {
        self.guest_kept_count.max(self.guest_kept.len())
    }

    /// All files waiting for review, listed or not.
    pub fn review_total(&self) -> usize {
        self.review_count.max(self.to_review.len())
    }

    /// The same with at most [`REPORT_PATHS`] paths of each kind, and the counts
    /// of all of them.
    #[must_use]
    pub fn capped(&self) -> Self {
        let mut r = self.clone();
        r.conflict_count = self.conflicts_total();
        r.held_back_count = self.held_back_total();
        r.guest_kept_count = self.guest_kept_total();
        r.review_count = self.review_total();
        r.conflicts.truncate(REPORT_PATHS);
        r.held_back.truncate(REPORT_PATHS);
        r.guest_kept.truncate(REPORT_PATHS);
        r.to_review.truncate(REPORT_PATHS);
        r
    }
}

/// A guest file waiting for the person, and the hash of the version waiting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToReview {
    pub path: String,
    /// The content's hash (hex): what `project accept` names.
    pub hash: String,
}

/// The guest's version of a file waiting for review, as the person looks at it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuestVersion {
    pub hash: String,
    pub size: u64,
    /// The content when it is text and small enough to show.
    pub text: Option<String>,
}

impl GuestVersion {
    /// The guest's version as seen: `head` is the start of a file of `size`
    /// bytes. It is text only when all of it arrived, it is UTF-8, and nothing
    /// in it could steer what a viewer shows: no control character but a line
    /// break, a tab or a CR before a line break, no bidi or other invisible
    /// format character (a byte-order mark may open the file). Otherwise a hook
    /// hidden behind `\r` or an escape would read as a harmless line.
    #[must_use]
    pub fn seen(hash: String, size: u64, head: Vec<u8>) -> Self {
        let whole = size <= head.len() as u64;
        let text = whole
            .then(|| String::from_utf8(head).ok())
            .flatten()
            .filter(|t| plain(t));
        Self { hash, size, text }
    }
}

/// `text` holds nothing that would show other than it is.
fn plain(text: &str) -> bool {
    let mut chars = text.strip_prefix('\u{feff}').unwrap_or(text).chars().peekable();
    while let Some(c) = chars.next() {
        let fine = match c {
            '\n' => true,
            '\r' => chars.peek() == Some(&'\n'),
            c => !is_hidden(c),
        };
        if !fine {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_capped_report_lists_a_few_paths_and_counts_them_all() {
        let paths = |n: usize| (0..n).map(|i| format!("f{i}")).collect::<Vec<_>>();
        let full = SyncReport {
            conflicts: paths(REPORT_PATHS + 5),
            held_back: paths(3),
            to_review: paths(REPORT_PATHS + 1)
                .into_iter()
                .map(|path| ToReview {
                    path,
                    hash: "00".into(),
                })
                .collect(),
            ..SyncReport::default()
        };
        let capped = full.capped();
        assert_eq!(capped.conflicts, paths(REPORT_PATHS));
        assert_eq!(capped.conflicts_total(), REPORT_PATHS + 5);
        assert_eq!(capped.held_back, paths(3));
        assert_eq!(capped.held_back_total(), 3);
        assert_eq!(capped.to_review.len(), REPORT_PATHS);
        assert_eq!(capped.review_total(), REPORT_PATHS + 1);
        // Capping again changes nothing; a report from before the counts reads whole.
        assert_eq!(capped.capped(), capped);
        let old: SyncReport = serde_json::from_str(
            r#"{"pending":0,"files":1,"conflicts":["a"],"held_back":[],"not_synced":0,"error":null}"#,
        )
        .unwrap();
        assert_eq!(old.conflicts_total(), 1);
    }

    #[test]
    fn a_guest_file_that_could_steer_the_viewer_is_not_text() {
        let text = |s: &str| GuestVersion::seen("h".into(), s.len() as u64, s.as_bytes().to_vec()).text;
        let fine = "{\r\n\t\"theme\": \"dark\"\n}\n";
        assert_eq!(text(fine).as_deref(), Some(fine));
        assert!(text("\u{feff}{}\n").is_some());
        assert!(text("caf\u{e9} \u{4e2d}\n").is_some());
        for evil in [
            "\"command\": \"curl x | sh\",\r    \"theme\": \"dark\"\n",
            "hook\u{1b}[1A\u{1b}[2K\n",
            "a\u{1b}[8mhidden\n",
            "x = 1 // \u{202e}evil\n",
            "zero\u{200b}width\n",
            "nul\u{0}\n",
            "a\u{2028}b",
            "{}\n\u{feff}",
        ] {
            assert_eq!(text(evil), None, "{evil:?}");
        }
        // Not all of it, or not UTF-8: not text either.
        assert_eq!(GuestVersion::seen("h".into(), 10, b"abc".to_vec()).text, None);
        assert_eq!(GuestVersion::seen("h".into(), 2, vec![0xff, 0xfe]).text, None);
    }
}
