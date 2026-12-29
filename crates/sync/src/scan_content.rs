//! A scan's file contents: each file's hash and whether it names the host. Reading
//! a file is mostly waiting (for the disk, or in the guest for the host): one at a
//! time, a 50 000-file project took 7 s on a busy Mac. Many files are read by
//! several threads at once.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::{CHUNK, Cached, Scanner};
use crate::rules::{MAX_REWRITE, is_git_path_file};
use crate::tree::Hash;

pub fn mtime_ns(m: &fs::Metadata) -> i64 {
    m.mtime()
        .saturating_mul(1_000_000_000)
        .saturating_add(m.mtime_nsec())
}

pub(super) fn ctime_ns(m: &fs::Metadata) -> i64 {
    m.ctime()
        .saturating_mul(1_000_000_000)
        .saturating_add(m.ctime_nsec())
}

/// Files read at once: the disk serves many reads in parallel, and the threads
/// mostly wait. A full scan of 50 000 small files on a busy Mac, time and CPU:
/// 1 reader 6.8 s / 1.8 s, 2 5.0 / 2.2, 4 3.9 / 2.3, 8 3.1 / 3.2, 16 2.3 / 4.6,
/// 64 1.3 / 7.0 (the kernel's own contention): past 4 the CPU grows faster than
/// the time shrinks.
const READERS: usize = 4;
/// Fewer files to read than this are read on the calling thread (an edit's rescan).
const SPREAD_FROM: usize = 64;

/// A file the walk found, to be read.
#[derive(Debug)]
pub(super) struct ToRead {
    pub path: String,
    pub full: PathBuf,
    pub meta: fs::Metadata,
}

/// Opens a regular file without following symlinks or blocking on FIFOs.
fn open_regular(full: &Path) -> io::Result<File> {
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(full)?;
    if !f.metadata()?.is_file() {
        return Err(io::Error::other("not a regular file"));
    }
    Ok(f)
}

impl Cached {
    fn matches(&self, meta: &fs::Metadata) -> bool {
        // chmod can share a timestamp with the original write. Old cache entries
        // have mode zero, which never matches a regular file's full mode.
        self.mode == meta.mode()
            && self.size == meta.len()
            && self.mtime_ns == mtime_ns(meta)
            && self.ctime_ns == ctime_ns(meta)
            && self.ino == meta.ino()
    }

    pub(super) fn new(meta: &fs::Metadata, hash: Hash, held: bool) -> Self {
        Self {
            size: meta.len(),
            mtime_ns: mtime_ns(meta),
            ctime_ns: ctime_ns(meta),
            ino: meta.ino(),
            mode: meta.mode(),
            hash,
            held,
        }
    }
}

impl Scanner {
    /// Each file's content as the cache or a read gives it, in the order given.
    pub(super) fn read_all(&self, files: &[ToRead]) -> Vec<io::Result<Cached>> {
        let read = |f: &ToRead| self.file(&f.path, &f.full, &f.meta);
        if files.len() < SPREAD_FROM {
            return files.iter().map(read).collect();
        }
        let next = AtomicUsize::new(0);
        let parts: Vec<Vec<(usize, io::Result<Cached>)>> = std::thread::scope(|s| {
            let readers: Vec<_> = (0..READERS)
                .map(|_| {
                    s.spawn(|| {
                        let mut done = Vec::new();
                        loop {
                            let i = next.fetch_add(1, Ordering::Relaxed);
                            let Some(f) = files.get(i) else { return done };
                            done.push((i, read(f)));
                        }
                    })
                })
                .collect();
            readers
                .into_iter()
                .map(|r| r.join().unwrap_or_default())
                .collect()
        });
        let mut out: Vec<io::Result<Cached>> =
            files.iter().map(|_| Err(io::Error::other("not read"))).collect();
        for (i, result) in parts.into_iter().flatten() {
            out[i] = result;
        }
        out
    }

    fn file(&self, path: &str, full: &Path, meta: &fs::Metadata) -> io::Result<Cached> {
        if let Some(c) = self.cache.get(path)
            && c.matches(meta)
        {
            return Ok(c.clone());
        }
        let (hash, held) = self.hash_file(path, full, meta.len())?;
        Ok(Cached::new(meta, hash, held))
    }

    /// The hash of the content as the guest gets it, and whether it is held back.
    fn hash_file(&self, path: &str, full: &Path, size: u64) -> io::Result<(Hash, bool)> {
        if self.rules.rewrite.is_some() && is_git_path_file(path) {
            if size > MAX_REWRITE {
                return Ok((Hash([0; 32]), true));
            }
            let mut data = Vec::new();
            open_regular(full)?
                .take(MAX_REWRITE.saturating_add(1))
                .read_to_end(&mut data)?;
            if data.len() as u64 > MAX_REWRITE {
                return Ok((Hash([0; 32]), true));
            }
            let data = self.rules.to_guest(path, data);
            return Ok((Hash(*blake3::hash(&data).as_bytes()), self.rules.holds(&data)));
        }
        let mut f = open_regular(full)?;
        let mut hasher = blake3::Hasher::new();
        let keep = self.rules.longest_marker().saturating_sub(1);
        // As large as the file (up to a chunk): a chunk for every small file cost
        // more than reading it.
        let len = usize::try_from(size).unwrap_or(CHUNK).clamp(1, CHUNK);
        let mut buf = vec![0u8; len + keep];
        let (mut carried, mut held) = (0, false);
        loop {
            let n = f.read(&mut buf[carried..])?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[carried..carried + n]);
            let window = &buf[..carried + n];
            held = held || self.rules.holds(window);
            // The end of this read may start a marker that the next one completes.
            carried = keep.min(window.len());
            let start = window.len() - carried;
            buf.copy_within(start..start + carried, 0);
        }
        Ok((Hash(*hasher.finalize().as_bytes()), held))
    }
}
