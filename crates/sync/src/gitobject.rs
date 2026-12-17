//! Git's objects as the Mac keeps them. Git names an object by the hash of its
//! content and never checks that again when it reads it: an object file whose
//! bytes are another object's makes `git show`, `git diff` and `git restore` on
//! the Mac give that other content. So what the guest sends under `objects/` is
//! taken only when it proves itself: a loose object whose inflated content hashes
//! to its name (SHA-1 or SHA-256 by the name's length), or a pack, whose index the
//! Mac's own git builds from it ([`crate::gitpack`]); the guest's indexes,
//! reverse indexes, bitmaps and multi-pack indexes never are. An object file the
//! Mac has is never replaced by the guest (gitpolicy's `Object`).

use std::io::{self, Write};

use flate2::write::ZlibDecoder;
use sha1::Digest as _;

use crate::names::fold;

/// The longest header git writes before an object's content (`blob 123\0`).
const HEADER_MAX: usize = 32;
/// The words of a refusal of a loose object that is not what its name says: the
/// same bytes always fail, so it is not tried again until they change.
pub const NOT_THE_OBJECT: &str = "is not the git object its name says";
/// Hex digits of a SHA-1 and a SHA-256 object name.
const SHA1_HEX: usize = 40;
const SHA256_HEX: usize = 64;

/// A file of git's object store, by its path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObjectFile {
    /// `objects/ab/cdef…`: the object's full name in hex.
    Loose(String),
    /// `objects/pack/pack-<hash>.pack`; whether its repository uses SHA-256.
    Pack { sha256: bool },
}

fn hex(s: &str) -> bool {
    s.bytes()
        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// What `rest` (folded, below an `objects` folder) is.
pub fn in_objects(rest: &[&str]) -> Option<ObjectFile> {
    match rest {
        [dir, name] if dir.len() == 2 && hex(dir) && hex(name) => {
            let full = format!("{dir}{name}");
            matches!(full.len(), SHA1_HEX | SHA256_HEX).then_some(ObjectFile::Loose(full))
        }
        ["pack", name] => {
            let id = name.strip_prefix("pack-")?.strip_suffix(".pack")?;
            (hex(id) && matches!(id.len(), SHA1_HEX | SHA256_HEX)).then_some(ObjectFile::Pack {
                sha256: id.len() == SHA256_HEX,
            })
        }
        _ => None,
    }
}

/// The object file `path` (relative, `/`-separated) is, wherever its `objects`
/// folder is (a `.git`, a submodule's, a bare repository's).
pub fn object_file(path: &str) -> Option<ObjectFile> {
    let folded: Vec<String> = path.split('/').map(fold).collect();
    let at = folded.iter().rposition(|p| p == "objects")?;
    let rest: Vec<&str> = folded[at + 1..].iter().map(String::as_str).collect();
    in_objects(&rest)
}

/// Whether `rest` (folded, below an `objects` folder) is what git derives from a
/// pack (index, reverse index, bitmap, times, markers, multi-pack index): each
/// side's git makes its own.
pub fn is_pack_companion(rest: &[&str]) -> bool {
    match rest {
        ["pack", name] => {
            name.starts_with("multi-pack-index")
                || name.strip_prefix("pack-").is_some_and(|n| {
                    [".idx", ".rev", ".bitmap", ".mtimes", ".keep", ".promisor"]
                        .iter()
                        .any(|ext| n.ends_with(ext))
                })
        }
        ["pack", "multi-pack-index.d", ..] => true,
        _ => false,
    }
}

/// [`is_pack_companion`] for a whole relative path.
pub fn is_companion_path(path: &str) -> bool {
    let folded: Vec<String> = path.split('/').map(fold).collect();
    folded.iter().rposition(|p| p == "objects").is_some_and(|at| {
        let rest: Vec<&str> = folded[at + 1..].iter().map(String::as_str).collect();
        is_pack_companion(&rest)
    })
}

enum Hasher {
    Sha1(sha1::Sha1),
    Sha256(sha2::Sha256),
}

/// Where the inflated bytes go: git's header (`<type> <size>\0`) read first, so
/// an object declaring more than the file limit is refused before it is
/// inflated, and nothing past the declared size is taken; all of it hashed.
struct Inflated {
    hasher: Hasher,
    header: Vec<u8>,
    /// The size the header declares, once read.
    declared: Option<u64>,
    /// Content bytes after the header.
    body: u64,
    limit: u64,
}

impl Inflated {
    /// Reads the header from the start of `buf`; the content bytes after it.
    fn header<'b>(&mut self, buf: &'b [u8]) -> io::Result<&'b [u8]> {
        if self.declared.is_some() {
            return Ok(buf);
        }
        let Some(end) = buf.iter().position(|&b| b == 0) else {
            self.header.extend_from_slice(buf);
            return if self.header.len() > HEADER_MAX {
                Err(io::Error::other("no object header"))
            } else {
                Ok(&[])
            };
        };
        self.header.extend_from_slice(&buf[..end]);
        let size = std::str::from_utf8(&self.header)
            .ok()
            .and_then(|h| h.split_once(' '))
            .filter(|(kind, _)| matches!(*kind, "blob" | "tree" | "commit" | "tag"))
            .and_then(|(_, size)| size.parse::<u64>().ok())
            .ok_or_else(|| io::Error::other("no object header"))?;
        if size > self.limit {
            return Err(io::Error::other("declares more than the file limit"));
        }
        self.declared = Some(size);
        Ok(&buf[end + 1..])
    }
}

impl Write for Inflated {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let content = self.header(buf)?;
        self.body = self
            .body
            .saturating_add(u64::try_from(content.len()).unwrap_or(u64::MAX));
        if self.declared.is_some_and(|d| self.body > d) {
            return Err(io::Error::other("longer than it declares"));
        }
        match &mut self.hasher {
            Hasher::Sha1(h) => h.update(buf),
            Hasher::Sha256(h) => h.update(buf),
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Checks the bytes of a loose object as they pass: inflated and hashed.
pub struct LooseCheck {
    name: String,
    decoder: ZlibDecoder<Inflated>,
    broken: bool,
}

impl std::fmt::Debug for LooseCheck {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LooseCheck")
            .field("name", &self.name)
            .field("broken", &self.broken)
            .finish_non_exhaustive()
    }
}

impl LooseCheck {
    /// For the loose object named `name` (hex, 40 or 64 digits), whose content
    /// may be `limit` bytes at most.
    pub fn new(name: String, limit: u64) -> Self {
        let hasher = if name.len() == SHA256_HEX {
            Hasher::Sha256(sha2::Sha256::new())
        } else {
            Hasher::Sha1(sha1::Sha1::new())
        };
        Self {
            name,
            decoder: ZlibDecoder::new(Inflated {
                hasher,
                header: Vec::new(),
                declared: None,
                body: 0,
                limit,
            }),
            broken: false,
        }
    }

    /// Takes the next bytes of the file.
    pub fn feed(&mut self, buf: &[u8]) {
        if !self.broken && self.decoder.write_all(buf).is_err() {
            self.broken = true;
        }
    }

    /// Whether all the bytes were one object of this name.
    pub fn holds(self) -> bool {
        if self.broken {
            return false;
        }
        let Ok(inflated) = self.decoder.finish() else {
            return false;
        };
        if inflated.declared != Some(inflated.body) {
            return false;
        }
        let digest: Vec<u8> = match inflated.hasher {
            Hasher::Sha1(h) => h.finalize().to_vec(),
            Hasher::Sha256(h) => h.finalize().to_vec(),
        };
        let named: Option<Vec<u8>> = (0..self.name.len())
            .step_by(2)
            .map(|i| {
                self.name
                    .get(i..i + 2)
                    .and_then(|d| u8::from_str_radix(d, 16).ok())
            })
            .collect();
        named.is_some_and(|n| n == digest)
    }
}

#[cfg(test)]
#[path = "gitobject_tests.rs"]
mod tests;
