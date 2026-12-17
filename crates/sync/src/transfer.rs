//! Moving one file's content over the stream, on either side.

use std::io::{self, Read, Write};

use crate::fsops::{Refusal, Root};
use crate::landing::Landing;
use crate::rules::MAX_REWRITE;
use crate::scan::{Rules, is_git_path_file};
use crate::tree::{Entry, Hash};
use crate::wire::{WireError, recv_content, send_content};

/// Writes through while hashing what passes.
#[derive(Debug)]
pub struct HashingWriter<'a, W: Write> {
    out: &'a mut W,
    hasher: blake3::Hasher,
}

impl<'a, W: Write> HashingWriter<'a, W> {
    pub fn new(out: &'a mut W) -> Self {
        Self {
            out,
            hasher: blake3::Hasher::new(),
        }
    }

    pub fn finish(self) -> Hash {
        Hash(*self.hasher.finalize().as_bytes())
    }
}

impl<W: Write> Write for HashingWriter<'_, W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.out.write(buf)?;
        self.hasher.update(&buf[..n]);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}

/// What a received file must be: the size, content and mode the receiver planned for.
/// The host pins every file it takes from the guest to the guest's own listing, so
/// a guest cannot list one content (the one the person accepted) and send another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Planned {
    pub size: u64,
    pub hash: Hash,
    pub exec: bool,
}

impl Planned {
    pub fn of(entry: &Entry) -> Option<Self> {
        match entry {
            Entry::File { size, hash, exec, .. } => Some(Self {
                size: *size,
                hash: *hash,
                exec: *exec,
            }),
            _ => None,
        }
    }
}

/// A file about to arrive: where, as the sender describes it, what is at the path
/// now (`expect`) and, when the receiver planned for one, the content it must have.
#[derive(Debug, Clone, Copy)]
pub struct Arriving<'a> {
    pub path: &'a str,
    pub exec: bool,
    pub mtime_ns: i64,
    pub expect: Option<&'a Entry>,
    pub planned: Option<Planned>,
}

/// Receives content from `r` into the arriving file. With `rules` (the host), git's
/// path files are turned back into the host's form; the hash is always of the content
/// as sent (the guest's form). With a planned content, any other content or mode is
/// refused and its temporary file dropped. The outer error breaks the stream; the
/// inner one refuses.
pub fn receive_file(
    root: &Root,
    r: &mut impl Read,
    file: &Arriving<'_>,
    rules: Option<&Rules>,
    max_file: u64,
) -> Result<Result<Entry, Refusal>, WireError> {
    let &Arriving {
        path,
        exec,
        mtime_ns,
        expect,
        planned,
    } = file;
    let rewrite = rules.filter(|_| is_git_path_file(path));
    let mut cap = planned.map_or(max_file, |p| p.size.min(max_file));
    if rewrite.is_some() {
        cap = cap.min(MAX_REWRITE);
    }
    if planned.is_some_and(|p| p.exec != exec) {
        recv_content(r, &mut io::sink(), cap)?;
        return Ok(Err(Refusal(format!("{path} came with another mode than listed"))));
    }
    let (mut broke, mut read) = (None, false);
    let result = root.write_file(path, exec, mtime_ns, expect, |f| {
        read = true;
        let outcome = if let Some(rules) = rewrite {
            let mut data = Vec::new();
            let mut hashing = HashingWriter::new(&mut data);
            let got = recv_content(r, &mut hashing, cap).map(|whole| (hashing.finish(), whole));
            got.map(|(hash, whole)| (hash, whole, Some(rules.to_host(path, data))))
        } else if rules.is_some() {
            // The host: what lands on the Mac is checked as it is written.
            let mut landing = Landing::new(path, expect.is_some(), max_file, f);
            let mut hashing = HashingWriter::new(&mut landing);
            let got = recv_content(r, &mut hashing, cap).map(|whole| (hashing.finish(), whole, None));
            if got.is_ok() {
                landing.verdict(path)?;
            }
            got
        } else {
            let mut hashing = HashingWriter::new(f);
            recv_content(r, &mut hashing, cap).map(|whole| (hashing.finish(), whole, None))
        };
        match outcome {
            Ok((hash, _, _)) if planned.is_some_and(|p| p.hash != hash) => Err(io::Error::other(format!(
                "{path} came with other content than listed"
            ))),
            Ok((hash, whole, data)) => {
                if let Some(data) = data {
                    f.write_all(&data)?;
                }
                Ok((hash, whole))
            }
            Err(e) => {
                broke = Some(e);
                Err(io::Error::other("the stream broke"))
            }
        }
    });
    if let Some(e) = broke {
        return Err(e);
    }
    if !read {
        // Refused before the content was read: it is still on the stream.
        recv_content(r, &mut io::sink(), cap)?;
    }
    // The host: a pack is taken only with the index the Mac's git builds for it.
    Ok(match rules {
        Some(_) => crate::gitpack::after_landing(root, path, result),
        None => result,
    })
}

/// Sends `path`'s content as the other side should get it (with `rules`, the host's
/// git path files in the guest's form). An unreadable file ends its content as not
/// whole, so the receiver drops it.
pub fn send_file(
    w: &mut impl Write,
    file: &mut std::fs::File,
    meta: &std::fs::Metadata,
    path: &str,
    rules: Option<&Rules>,
) -> io::Result<()> {
    let check = file.try_clone()?;
    match rules.filter(|_| is_git_path_file(path)) {
        Some(rules) => {
            let mut data = Vec::new();
            let read = file.read_to_end(&mut data);
            let data = rules.to_guest(path, data);
            send_content(w, &mut data.as_slice(), || {
                read.is_ok() && Root::unchanged(&check, meta)
            })
        }
        None => send_content(w, file, || Root::unchanged(&check, meta)),
    }
}
