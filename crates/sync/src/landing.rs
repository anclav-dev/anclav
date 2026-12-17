//! What may land on the Mac from the guest, checked on the bytes that land there,
//! whichever way they come (streamed from the guest, or copied from a file the Mac
//! already has with the same content): a `packed-refs` naming replace refs, a
//! git object that is not what its name says, or one that would replace an object
//! the Mac has ([`crate::gitobject`]).

use std::io::{self, Write};

use crate::gitobject::{LooseCheck, NOT_THE_OBJECT, ObjectFile, object_file};

/// Refs git on the Mac reads instead of objects (`gitpolicy`): a `packed-refs` from
/// the guest naming one is not taken.
const REPLACE_REF: &[u8] = b"refs/replace/";

/// Watches the bytes written to one path on the Mac, across write boundaries;
/// [`Landing::verdict`] says whether they may stay.
pub(crate) struct Landing<'a, W: Write> {
    out: &'a mut W,
    watching: bool,
    tail: Vec<u8>,
    found: bool,
    /// The path is a git object file, and something is at it on the Mac now.
    replaces_object: bool,
    loose: Option<LooseCheck>,
}

impl<'a, W: Write> Landing<'a, W> {
    /// The bytes about to be written to `path` on the Mac through `out`;
    /// `replaces`: something is at the path now; `max_file`: the project's file
    /// limit (a git object declaring more is refused before it is inflated).
    pub(crate) fn new(path: &str, replaces: bool, max_file: u64, out: &'a mut W) -> Self {
        let object = object_file(path);
        Self {
            out,
            watching: is_packed_refs(path),
            tail: Vec::new(),
            found: false,
            replaces_object: replaces && object.is_some(),
            loose: match object {
                Some(ObjectFile::Loose(name)) => Some(LooseCheck::new(name, max_file)),
                _ => None,
            },
        }
    }

    /// Whether what passed may stay at `path`; the error refuses it.
    pub(crate) fn verdict(&mut self, path: &str) -> io::Result<()> {
        if self.replaces_object {
            return Err(io::Error::other(format!(
                "{path} is a git object this computer has: the machine may not replace it"
            )));
        }
        if self.loose.take().is_some_and(|c| !c.holds()) {
            return Err(io::Error::other(format!(
                "{path} from the machine {NOT_THE_OBJECT}: held"
            )));
        }
        if self.found {
            return Err(io::Error::other(format!(
                "{path} from the machine names replace refs (refs/replace/), which would make git on \
                 this computer show other content than was committed: held"
            )));
        }
        Ok(())
    }
}

impl<W: Write> Write for Landing<'_, W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.out.write(buf)?;
        if self.watching {
            self.tail.extend_from_slice(&buf[..n]);
            self.found |= self.tail.windows(REPLACE_REF.len()).any(|w| w == REPLACE_REF);
            let keep = self.tail.len().saturating_sub(REPLACE_REF.len() - 1);
            self.tail.drain(..keep);
        }
        if let Some(loose) = &mut self.loose {
            loose.feed(&buf[..n]);
        }
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}

/// Whether `path` is a git `packed-refs` file, as the Mac reads names.
fn is_packed_refs(path: &str) -> bool {
    crate::names::fold(path.rsplit('/').next().unwrap_or(path)) == "packed-refs"
}
