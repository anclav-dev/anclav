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

use std::ffi::CString;
use std::fs::File;
use std::os::fd::OwnedFd;
use std::os::unix::fs::FileExt;
use std::path::{Component, Path};

use rustix::fs::{AtFlags, CWD, Dir, FileType, Mode, OFlags, openat, unlinkat};

use crate::browser_plan::PROFILE_SUBDIR;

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

/// Removes the cached answers to POST requests from the browser profile under
/// `home`; how many. A profile with no cache, or one whose folders are not
/// plain folders, is left as it is.
pub fn forget_post_answers(home: &Path) -> usize {
    let Some(entries_fd) = open_entries_dir(home) else {
        return 0;
    };
    let Ok(dir) = Dir::read_from(&entries_fd) else {
        return 0;
    };
    // Plain files only (plus unknown d_type, re-verified on the open fd):
    // no link is followed out of the folder.
    let files: Vec<CString> = dir
        .flatten()
        .filter(|e| matches!(e.file_type(), FileType::RegularFile | FileType::Unknown))
        .map(|e| e.file_name().to_owned())
        .filter(|name| name.as_c_str() != c"." && name.as_c_str() != c"..")
        .collect();
    if files.is_empty() {
        return 0;
    }
    // Each file costs a few small reads; the machine's cores share them.
    let workers = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(WORKERS);
    let share = files.len().div_ceil(workers).max(1);
    let entries_ref = &entries_fd;
    std::thread::scope(|s| {
        let done: Vec<_> = files
            .chunks(share)
            .map(|part| s.spawn(move || forget(entries_ref, part)))
            .collect();
        done.into_iter().map(|w| w.join().unwrap_or(0)).sum()
    })
}

/// Pins `home/<PROFILE_SUBDIR>/cache2/entries` with `O_NOFOLLOW` on every
/// directory component so no user-controlled intermediate symlink (`.local`,
/// `.local/share`, `browser`, `cache2`, `entries`) is ever followed.
fn open_entries_dir(home: &Path) -> Option<OwnedFd> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mut dir = openat(CWD, home, flags, Mode::empty()).ok()?;
    for part in Path::new(PROFILE_SUBDIR).components() {
        let Component::Normal(seg) = part else {
            return None;
        };
        dir = openat(&dir, seg, flags, Mode::empty()).ok()?;
    }
    for part in ENTRIES {
        dir = openat(&dir, part, flags, Mode::empty()).ok()?;
    }
    Some(dir)
}

/// Removes those of `files` in `dir` that hold an answer to a POST; how many.
fn forget(dir: &OwnedFd, files: &[CString]) -> usize {
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    files
        .iter()
        .filter(|name| {
            openat(dir, name.as_c_str(), flags, Mode::empty())
                .ok()
                .map(File::from)
                .filter(|f| f.metadata().is_ok_and(|m| m.is_file()))
                .and_then(|f| key(&f))
                .is_some_and(|k| is_post(&k))
        })
        .filter(|name| unlinkat(dir, name.as_c_str(), AtFlags::empty()).is_ok())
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
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::process::Command;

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
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().join(PROFILE_SUBDIR).join("cache2/entries");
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

        assert_eq!(forget_post_answers(home.path()), 4);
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
        assert_eq!(forget_post_answers(home.path()), 0);
    }

    #[test]
    fn nothing_is_followed_out_of_the_profile() {
        let home = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let outside = elsewhere.path().join("entries");
        fs::create_dir(&outside).unwrap();
        let outside_post = outside.join("post");
        let post_bytes = entry(10, POST, true);
        fs::write(&outside_post, &post_bytes).unwrap();
        let profile = home.path().join(PROFILE_SUBDIR);
        fs::create_dir_all(profile.join("cache2")).unwrap();
        symlink(&outside, profile.join("cache2/entries")).unwrap();
        assert_eq!(forget_post_answers(home.path()), 0);

        fs::remove_file(profile.join("cache2/entries")).unwrap();
        let entries_dir = profile.join("cache2/entries");
        fs::create_dir(&entries_dir).unwrap();
        let link = entries_dir.join("link");
        symlink(&outside_post, &link).unwrap();
        let real_post = entries_dir.join("real-post");
        fs::write(&real_post, &post_bytes).unwrap();
        let fifo = entries_dir.join("fifo");
        let has_fifo = Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .is_ok_and(|s| s.success());

        assert_eq!(forget_post_answers(home.path()), 1);
        assert!(!real_post.exists(), "real POST entry is removed");
        assert!(fs::symlink_metadata(&link).is_ok(), "symlink is skipped");
        assert_eq!(fs::read(&outside_post).unwrap(), post_bytes);
        if has_fifo {
            assert!(fs::symlink_metadata(&fifo).is_ok(), "FIFO is skipped");
        }

        // Simulate a TOCTOU swap where a candidate name became a symlink before openat.
        let entries_fd = open_entries_dir(home.path()).unwrap();
        assert_eq!(forget(&entries_fd, &[CString::new("link").unwrap()]), 0);
        assert!(fs::symlink_metadata(&link).is_ok());
        assert_eq!(fs::read(&outside_post).unwrap(), post_bytes);

        // Symlinked intermediate `.local/share` component is refused.
        let home2 = tempfile::tempdir().unwrap();
        let outside_share = elsewhere.path().join("share");
        let outside_share_post = outside_share.join("browser/cache2/entries/post");
        fs::create_dir_all(outside_share_post.parent().unwrap()).unwrap();
        fs::write(&outside_share_post, &post_bytes).unwrap();
        fs::create_dir(home2.path().join(".local")).unwrap();
        symlink(&outside_share, home2.path().join(".local/share")).unwrap();
        assert_eq!(forget_post_answers(home2.path()), 0);
        assert_eq!(fs::read(&outside_share_post).unwrap(), post_bytes);

        // Symlinked home dir and missing home dir are also refused.
        let linked_home = elsewhere.path().join("linked-home");
        symlink(home.path(), &linked_home).unwrap();
        assert_eq!(forget_post_answers(&linked_home), 0);
        assert_eq!(forget_post_answers(Path::new("/nonexistent")), 0);
    }
}
