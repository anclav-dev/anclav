//! The browser's HTTP cache before each start: the answers it filed to POST
//! requests are taken out, everything else stays (ADR 0009, "Cached answers to
//! POST requests").
//!
//! Firefox numbers a run's POSTs from the second the run started and files each
//! answer under its number. A run started a few seconds after the last meets
//! that run's numbers again, and a tab it brings back is handed the old answer
//! without the site being asked. Those answers are only of use to the run that
//! made them, so none is kept for the next.
//!
//! An entry's key is read from its metadata at the end of its file (Firefox's
//! `CacheFileMetadata`): a file that does not read as one is left alone.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "used by the Linux-only modules")
)]

use std::fs::{self, File};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};

/// Where the entries are, in the browser's profile folder.
const ENTRIES: [&str; 2] = ["cache2", "entries"];
/// The data before the metadata is hashed in chunks of this size, two bytes each.
const CHUNK: u64 = 256 * 1024;
/// The metadata header: eight big-endian words, the key's length the seventh.
const HEADER_LEN: u64 = 32;
const KEY_LEN_AT: usize = 24;
/// Header versions whose layout is the one above (1 is shorter: left alone).
const HEADER_VERSIONS: [u32; 3] = [2, 3, 4];
/// The trailer's version word in the current layout: `[version][offset | flag]`.
/// Older entries end with the offset alone.
const TRAILER_VERSION: u32 = 4;
/// Set in the offset word of an encrypted entry, whose key cannot be read.
const ENCRYPTED: u32 = 0x8000_0000;
/// At most this many threads read the entries.
const WORKERS: usize = 4;
/// No key is longer: beyond this a file is taken for something else.
const KEY_MAX: u64 = 64 * 1024;

/// Removes the cached answers to POST requests from the profile at `profile`;
/// how many. A profile with no cache, or one whose folders are not plain
/// folders, is left as it is.
pub fn forget_post_answers(profile: &Path) -> usize {
    let mut dir = profile.to_owned();
    for part in ENTRIES {
        dir.push(part);
        if !fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir()) {
            return 0;
        }
    }
    let Ok(files) = fs::read_dir(&dir) else { return 0 };
    // Plain files only: no link is followed out of the folder.
    let files: Vec<PathBuf> = files
        .flatten()
        .filter(|f| f.file_type().is_ok_and(|t| t.is_file()))
        .map(|f| f.path())
        .collect();
    // Each file costs a few small reads; the machine's cores share them.
    let workers = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(WORKERS);
    let share = files.len().div_ceil(workers).max(1);
    std::thread::scope(|s| {
        let done: Vec<_> = files.chunks(share).map(|part| s.spawn(|| forget(part))).collect();
        done.into_iter().map(|w| w.join().unwrap_or(0)).sum()
    })
}

/// Removes those of `files` that hold an answer to a POST; how many.
fn forget(files: &[PathBuf]) -> usize {
    files
        .iter()
        .filter(|path| {
            File::open(path)
                .ok()
                .and_then(|f| key(&f))
                .is_some_and(|k| is_post(&k))
        })
        .filter(|path| fs::remove_file(path).is_ok())
        .count()
}

/// How much of a file's end is read at once: all the metadata of most entries.
const TAIL: u64 = 4096;

/// A file's last [`TAIL`] bytes, read once; what lies before them (the key of
/// an entry with long response headers) is read apart.
struct Tail<'a> {
    file: &'a File,
    start: u64,
    bytes: Vec<u8>,
}

impl Tail<'_> {
    fn read(file: &File) -> Option<Tail<'_>> {
        let size = file.metadata().ok()?.len();
        let start = size.saturating_sub(TAIL);
        let mut bytes = vec![0u8; usize::try_from(size - start).ok()?];
        file.read_exact_at(&mut bytes, start).ok()?;
        Some(Tail { file, start, bytes })
    }

    fn size(&self) -> u64 {
        self.start + self.bytes.len() as u64
    }

    fn bytes(&self, at: u64, len: u64) -> Option<Vec<u8>> {
        let end = at.checked_add(len)?;
        if at >= self.start {
            let from = usize::try_from(at - self.start).ok()?;
            let to = usize::try_from(end - self.start).ok()?;
            return self.bytes.get(from..to).map(<[u8]>::to_vec);
        }
        let mut b = vec![0u8; usize::try_from(len).ok()?];
        self.file.read_exact_at(&mut b, at).ok()?;
        Some(b)
    }

    fn word(&self, at: u64) -> Option<u32> {
        Some(u32::from_be_bytes(self.bytes(at, 4)?.try_into().ok()?))
    }
}

/// The entry's key, or None when the file does not read as an entry.
fn key(f: &File) -> Option<Vec<u8>> {
    let tail = Tail::read(f)?;
    let size = tail.size();
    let last = tail.word(size.checked_sub(4)?)?;
    let before = size.checked_sub(8).and_then(|at| tail.word(at));
    let (offset, trailer) = if before == Some(TRAILER_VERSION) {
        if last & ENCRYPTED != 0 {
            return None;
        }
        (u64::from(last), 8)
    } else {
        (u64::from(last), 4)
    };
    let end = size.checked_sub(trailer)?;
    let header = offset + 4 + 2 * offset.div_ceil(CHUNK);
    if header + HEADER_LEN > end {
        return None;
    }
    let h = tail.bytes(header, HEADER_LEN)?;
    let field = |at: usize| u32::from_be_bytes([h[at], h[at + 1], h[at + 2], h[at + 3]]);
    if !HEADER_VERSIONS.contains(&field(0)) {
        return None;
    }
    let len = u64::from(field(KEY_LEN_AT));
    let at = header + HEADER_LEN;
    if len > KEY_MAX || at + len + 1 > end {
        return None;
    }
    let mut k = tail.bytes(at, len + 1)?;
    // The key is followed by its terminating zero.
    (k.pop() == Some(0)).then_some(k)
}

/// Whether a key (`tag value,` pairs, then `:` and the URL; a comma inside a
/// value is doubled) has an id tag `~` that is a POST's number.
fn is_post(key: &[u8]) -> bool {
    let mut rest = key;
    while let Some((&tag, after)) = rest.split_first() {
        if tag == b':' {
            return false;
        }
        let mut end = 0;
        loop {
            match after.get(end) {
                None => return false,
                Some(b',') if after.get(end + 1) == Some(&b',') => end += 2,
                Some(b',') => break,
                Some(_) => end += 1,
            }
        }
        let value = &after[..end];
        if tag == b'~' {
            return !value.is_empty() && value.iter().all(u8::is_ascii_digit);
        }
        rest = &after[end + 1..];
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An entry as Firefox writes it: `data`, then the metadata (hashes, the
    /// header, the key and its zero, some elements), then the trailer.
    fn entry(data_len: usize, key: &str, new_trailer: bool) -> Vec<u8> {
        entry_with(data_len, key, new_trailer, 1)
    }

    /// With the response's headers `heads` times over: long ones put the key
    /// before the part of the file read first.
    fn entry_with(data_len: usize, key: &str, new_trailer: bool, heads: usize) -> Vec<u8> {
        let mut f = vec![7u8; data_len];
        let offset = u32::try_from(data_len).unwrap();
        f.extend([0xAB; 4]);
        f.extend(vec![0xCD; 2 * data_len.div_ceil(256 * 1024)]);
        let key_len = u32::try_from(key.len()).unwrap();
        for w in [4, 1, 0, 0, 0, 0, key_len, 0] {
            f.extend(u32::to_be_bytes(w));
        }
        f.extend(key.as_bytes());
        f.push(0);
        f.extend(b"response-head\0HTTP/1.1 200 OK\r\n\0".repeat(heads));
        if new_trailer {
            f.extend(TRAILER_VERSION.to_be_bytes());
        }
        f.extend(offset.to_be_bytes());
        f
    }

    const POST: &str = "O^partitionKey=%28http%2Cother.example%29,~1796808956,:http://other.example/report";
    const GET: &str = "O^partitionKey=%28http%2Cother.example%29,:http://other.example/";

    #[test]
    fn a_post_number_is_told_from_other_ids_and_from_the_url() {
        assert!(is_post(POST.as_bytes()));
        assert!(is_post(b"a,~12,:http://x/"));
        assert!(!is_post(GET.as_bytes()));
        assert!(!is_post(b"~TRR,:https://dns/"));
        assert!(!is_post(b"~12HEAD,:http://x/"));
        assert!(!is_post(b":http://x/?a=~1,"));
        // A doubled comma is part of a value, not its end.
        assert!(!is_post(b"O^k=a,,~1,:http://x/"));
        assert!(!is_post(b"~1"));
    }

    #[test]
    fn only_answers_to_posts_are_removed_and_anything_else_stays() {
        let profile = tempfile::tempdir().unwrap();
        let dir = profile.path().join("cache2/entries");
        fs::create_dir_all(&dir).unwrap();
        let put = |name: &str, bytes: &[u8]| fs::write(dir.join(name), bytes).unwrap();
        put("post-new", &entry(1000, POST, true));
        put("post-old", &entry(300 * 1024, POST, false));
        put("post-empty", &entry(0, POST, true));
        put("post-long-heads", &entry_with(1000, POST, true, 500));
        put("get", &entry(1000, GET, true));
        let mut encrypted = entry(1000, POST, true);
        let n = encrypted.len();
        encrypted[n - 4] |= 0x80;
        put("encrypted", &encrypted);
        let cut = entry(1000, POST, true);
        put("cut", &cut[..cut.len() - 20]);
        put("short", b"ab");
        put("empty", b"");
        let mut huge = entry(10, POST, true);
        let n = huge.len();
        huge[n - 4..].copy_from_slice(&u32::MAX.to_be_bytes());
        put("huge-offset", &huge);
        fs::create_dir(dir.join("a-folder")).unwrap();

        assert_eq!(forget_post_answers(profile.path()), 4);
        let mut left: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(
            left,
            [
                "a-folder",
                "cut",
                "empty",
                "encrypted",
                "get",
                "huge-offset",
                "short"
            ]
        );
        assert_eq!(forget_post_answers(profile.path()), 0);
    }

    #[test]
    fn nothing_is_followed_out_of_the_profile() {
        let profile = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let outside = elsewhere.path().join("entries");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("post"), entry(10, POST, true)).unwrap();
        fs::create_dir(profile.path().join("cache2")).unwrap();
        std::os::unix::fs::symlink(&outside, profile.path().join("cache2/entries")).unwrap();
        assert_eq!(forget_post_answers(profile.path()), 0);

        fs::remove_file(profile.path().join("cache2/entries")).unwrap();
        fs::create_dir(profile.path().join("cache2/entries")).unwrap();
        std::os::unix::fs::symlink(outside.join("post"), profile.path().join("cache2/entries/link")).unwrap();
        assert_eq!(forget_post_answers(profile.path()), 0);
        assert!(outside.join("post").exists());
        assert_eq!(forget_post_answers(Path::new("/nonexistent")), 0);
    }
}
