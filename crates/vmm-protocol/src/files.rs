//! JSON files in the run directory, replaced atomically so a reader never sees half.

use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

/// Readable by the person only (0600), like everything in the run directory.
pub fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(PRIVATE_FILE)
        .open(&tmp)?;
    f.write_all(&serde_json::to_vec_pretty(value)?)?;
    drop(f);
    fs::rename(tmp, path)
}

const PRIVATE_FILE: u32 = 0o600;

pub fn read_json<T: DeserializeOwned>(path: &Path) -> io::Result<T> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

/// The file a kept journal moved aside (ADR 0025): `journal.jsonl.1`.
pub fn older_journal(f: &Path) -> PathBuf {
    f.with_extension("jsonl.1")
}

/// Rows a machine's journal keeps (in its memory, and read back from its file).
pub const JOURNAL_ROWS: usize = 500;

/// The lines of a kept journal, the older file's first.
fn journal_lines(f: &Path) -> impl Iterator<Item = String> {
    [older_journal(f), f.to_owned()]
        .into_iter()
        .filter_map(|path| File::open(path).ok())
        .flat_map(|file| BufReader::new(file).lines().map_while(Result::ok))
}

/// The last `last` of `items`, oldest first.
fn last_of<T>(items: impl Iterator<Item = T>, last: usize) -> Vec<T> {
    let mut out = VecDeque::new();
    for item in items {
        out.push_back(item);
        if out.len() > last {
            out.pop_front();
        }
    }
    out.into()
}

/// The entries of a kept journal, bodies too, oldest first, at most `last` of them.
pub fn read_journal(f: &Path, last: usize) -> Vec<anclav_domain::JournalEntry> {
    last_of(
        journal_lines(f).filter_map(|l| serde_json::from_str(&l).ok()),
        last,
    )
}

/// A line's row only: its bodies are skipped over, never built.
#[derive(serde::Deserialize)]
struct RowOnly {
    row: anclav_domain::JournalRow,
}

/// A line's number only.
#[derive(serde::Deserialize)]
struct IdOnly {
    row: Id,
}

#[derive(serde::Deserialize)]
struct Id {
    id: u64,
}

/// The rows of a kept journal newer than `after`, without their bodies, oldest
/// first, from its last [`JOURNAL_ROWS`].
pub fn read_journal_rows(f: &Path, after: u64) -> Vec<anclav_domain::JournalRow> {
    let rows = journal_lines(f).filter_map(|l| serde_json::from_str::<RowOnly>(&l).ok());
    let mut rows = last_of(rows.map(|r| r.row), JOURNAL_ROWS);
    rows.retain(|r| r.id > after);
    rows
}

/// Row `id` of a kept journal with its bodies; only that line is read whole.
pub fn read_journal_entry(f: &Path, id: u64) -> Option<anclav_domain::JournalEntry> {
    journal_lines(f)
        .filter(|l| serde_json::from_str::<IdOnly>(l).is_ok_and(|r| r.row.id == id))
        .last()
        .and_then(|l| serde_json::from_str(&l).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_leaves_no_temporary_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.json");
        write_json_atomic(&p, &vec![1, 2]).unwrap();
        assert_eq!(read_json::<Vec<i32>>(&p).unwrap(), vec![1, 2]);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    fn entry(id: u64, text: &str) -> anclav_domain::JournalEntry {
        let row = anclav_domain::JournalRow {
            id,
            at_ms: 0,
            duration_ms: 0,
            tool: "t".into(),
            provider: "p".into(),
            host: "h".into(),
            method: String::new(),
            path: String::new(),
            model: None,
            usage: anclav_domain::Usage::default(),
            outcome: anclav_domain::Outcome::Done,
            status: None,
            stream: false,
            stop: None,
            note: None,
            sent: 0,
            received: 0,
        };
        let mut e = anclav_domain::JournalEntry {
            row,
            request: anclav_domain::JournalBody::default(),
            response: anclav_domain::JournalBody::default(),
        };
        e.request.text = text.into();
        e
    }

    #[test]
    fn a_kept_journal_gives_its_rows_and_one_entry_from_both_files() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("journal.jsonl");
        let lines = |ids: std::ops::RangeInclusive<u64>| {
            ids.map(|i| serde_json::to_string(&entry(i, &format!("body {i}"))).unwrap() + "\n")
                .collect::<String>()
        };
        fs::write(older_journal(&f), lines(1..=3)).unwrap();
        fs::write(&f, lines(4..=5) + "not json\n").unwrap();
        let rows = read_journal_rows(&f, 2);
        assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), [3, 4, 5]);
        assert_eq!(read_journal_entry(&f, 2).unwrap().request.text, "body 2");
        assert!(read_journal_entry(&f, 9).is_none());
        assert_eq!(read_journal(&f, 2).len(), 2);
    }
}
