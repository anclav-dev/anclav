//! A checked file into its place under its own name: moved as it is, or
//! unpacked from zstd. Unpacking keeps the disk image sparse: runs of zeros
//! become holes, so a 4 GB root disk takes what its data takes. The signed
//! manifest says what a packed file unpacks to: the output stops with an error
//! the moment it is longer, and must be that size and that SHA-256 at the end,
//! so a packed bomb (or a mispacked file) fills nothing.

use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use ruzstd::decoding::StreamingDecoder;

use crate::error::ReleaseError;
use crate::manifest::{Artifact, Packing, Sha256};

/// The unit holes are made in: an APFS block multiple.
const BLOCK: usize = 64 * 1024;
const UNPACKING_SUFFIX: &str = ".unpacking";

/// Puts the checked `part` of `a` at `dest` and removes it.
pub(crate) fn into_place(a: &Artifact, part: &Path, dest: &Path) -> Result<(), ReleaseError> {
    match a.packing {
        Packing::None => fs::rename(part, dest)?,
        Packing::Zstd => {
            let mut tmp = dest.as_os_str().to_owned();
            tmp.push(UNPACKING_SUFFIX);
            let tmp = PathBuf::from(tmp);
            if let Err(e) = unzstd(a, part, &tmp) {
                let _ = fs::remove_file(&tmp);
                return Err(e);
            }
            fs::rename(&tmp, dest)?;
            fs::remove_file(part)?;
        }
    }
    Ok(())
}

/// Every zstd frame of `from` one after another into `to`, zeros as holes,
/// no further than the size `a` says it unpacks to, and exactly that file.
fn unzstd(a: &Artifact, from: &Path, to: &Path) -> Result<(), ReleaseError> {
    let (limit, damaged) = (a.unpacked_bytes(), || ReleaseError::Damaged(a.name.clone()));
    let mut sum = Sha256::new();
    let mut source = BufReader::new(File::open(from)?);
    let mut out = File::create(to)?;
    let mut buf = vec![0u8; BLOCK];
    let mut at: u64 = 0;
    while !source.fill_buf()?.is_empty() {
        let mut frame = StreamingDecoder::new(&mut source)
            .map_err(|e| ReleaseError::Malformed(format!("packed file: {e}")))?;
        loop {
            let n = read_full(&mut frame, &mut buf)?;
            if n == 0 {
                break;
            }
            at += n as u64;
            if at > limit {
                return Err(damaged());
            }
            sum.update(&buf[..n]);
            if buf[..n].iter().all(|&b| b == 0) {
                out.seek(SeekFrom::Current(i64::try_from(n).unwrap_or(i64::MAX)))?;
            } else {
                out.write_all(&buf[..n])?;
            }
        }
    }
    if at != limit || sum.finish_hex() != a.unpacked_sha256() {
        return Err(damaged());
    }
    out.set_len(at)?;
    out.sync_all()?;
    Ok(())
}

/// Fills `buf` unless the stream ends first, so holes line up with blocks.
fn read_full(r: &mut impl Read, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match r.read(&mut buf[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}
