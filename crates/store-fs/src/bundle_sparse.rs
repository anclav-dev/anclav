//! Version 2 disk payload, inside the authenticated bundle stream.
//! After the Disk tag, each little-endian u64 offset precedes a normal framed
//! Disk entry with its own checksum. The logical length alone ends the list.
//! Offsets increase in whole MiB blocks. Only the last block can be short.
//! This bounds both record count and total decompression by the approved size.
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::unix::fs::FileExt;

use anclav_domain::BundleError;
use zeroize::Zeroizing;

use crate::bundle_crypto::io_to_bundle_err;
use crate::bundle_stream::{
    EntryCompression, EntryKind, StreamError, read_entry_kind, read_entry_to_vec, write_bytes_entry,
};
use crate::disks::MIB;

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn next_data(file: &File, offset: u64) -> io::Result<Option<u64>> {
    use rustix::fs::{SeekFrom, seek};
    use rustix::io::Errno;
    match seek(file, SeekFrom::Data(offset)) {
        Ok(pos) => Ok(Some(pos)),
        Err(Errno::NXIO) => Ok(None),
        // Some filesystems cannot report holes. Scan and omit zero blocks.
        Err(err)
            if err == Errno::INVAL
                || err == Errno::NOTSUP
                || err == Errno::OPNOTSUPP
                || err == Errno::NOSYS =>
        {
            Ok(Some(offset))
        }
        Err(err) => Err(err.into()),
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn next_data(_: &File, offset: u64) -> io::Result<Option<u64>> {
    Ok(Some(offset))
}

pub(super) fn write_disk(w: &mut impl Write, file: &File, len: u64) -> io::Result<()> {
    write_blocks(w, file, len, next_data)
}

fn write_blocks(
    w: &mut impl Write,
    file: &File,
    len: u64,
    mut find: impl FnMut(&File, u64) -> io::Result<Option<u64>>,
) -> io::Result<()> {
    w.write_all(&[EntryKind::Disk as u8])?;
    let mut buf = Zeroizing::new(vec![0; 1 << 20]);
    let mut cursor = 0;
    while cursor < len {
        let Some(data) = find(file, cursor)? else { break };
        if data < cursor || data >= len {
            return Err(io::Error::other("invalid disk data offset"));
        }
        let start = data - data % MIB;
        let size = (len - start).min(MIB);
        let chunk = &mut buf[..usize::try_from(size).map_err(|_| io::Error::other("block too large"))?];
        file.read_exact_at(chunk, start)?;
        if chunk.iter().any(|&byte| byte != 0) {
            w.write_all(&start.to_le_bytes())?;
            write_bytes_entry(w, EntryKind::Disk, EntryCompression::Gzip, chunk)?;
        }
        cursor = start + size;
    }
    w.write_all(&len.to_le_bytes())
}

pub(super) fn read_disk(
    r: &mut impl Read,
    len: u64,
    file: &mut File,
    mut before_write: impl FnMut(&File, u64, bool) -> io::Result<()>,
) -> Result<u64, StreamError> {
    let mut cursor = 0;
    let mut written_end = 0;
    loop {
        let mut bytes = [0; 8];
        r.read_exact(&mut bytes).map_err(io_to_bundle_err)?;
        let start = u64::from_le_bytes(bytes);
        if start == len {
            break;
        }
        if start < cursor || start > len || start % MIB != 0 || read_entry_kind(r)? != EntryKind::Disk {
            return Err(BundleError::InvalidFormat.into());
        }
        let size = (len - start).min(MIB);
        let block = read_entry_to_vec(r, size)?;
        if block.len() as u64 != size {
            return Err(BundleError::InvalidFormat.into());
        }
        cursor = start;
        for chunk in block.chunks(64 * 1024) {
            let count = chunk.len() as u64;
            if chunk.iter().any(|&byte| byte != 0) {
                before_write(file, count, cursor != written_end).map_err(StreamError::Io)?;
                file.write_all_at(chunk, cursor).map_err(StreamError::Io)?;
                written_end = cursor + count;
            }
            cursor += count;
        }
    }
    file.set_len(len).map_err(StreamError::Io)?;
    Ok(len)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempfile;

    fn restore(wire: &[u8], len: u64) -> Result<File, StreamError> {
        let mut out = tempfile().unwrap();
        read_disk(&mut &wire[..], len, &mut out, |_, _, _| Ok(()))?;
        Ok(out)
    }

    #[test]
    fn seek_and_sequential_scan_preserve_unaligned_data_and_trailing_holes() {
        let src = tempfile().unwrap();
        let len = 5 * MIB + 13;
        src.set_len(len).unwrap();
        src.write_all_at(b"cross-boundary", 2 * MIB - 3).unwrap();
        src.write_all_at(b"last", 4 * MIB + 1).unwrap();
        let mut fast = Vec::new();
        write_disk(&mut fast, &src, len).unwrap();
        let mut scan = Vec::new();
        write_blocks(&mut scan, &src, len, |_, pos| Ok(Some(pos))).unwrap();
        assert_eq!(fast, scan);
        assert_eq!(fast[0], EntryKind::Disk as u8);
        let out = restore(&fast[1..], len).unwrap();
        assert_eq!(out.metadata().unwrap().len(), len);
        let mut a = [0; 8192];
        let mut b = [0; 8192];
        for offset in (0..len).step_by(a.len()) {
            let n = src.read_at(&mut a, offset).unwrap();
            out.read_exact_at(&mut b[..n], offset).unwrap();
            assert_eq!(a[..n], b[..n]);
        }
    }

    #[test]
    fn dense_disk_with_a_short_last_block_round_trips_without_seek_data() {
        let src = tempfile().unwrap();
        let mut data = vec![0x93; 2 * 1024 * 1024 + 7];
        data[100..200].fill(0);
        src.write_all_at(&data, 0).unwrap();
        let len = data.len() as u64;
        let mut wire = Vec::new();
        write_blocks(&mut wire, &src, len, |_, pos| Ok(Some(pos))).unwrap();
        let out = restore(&wire[1..], len).unwrap();
        assert_eq!(out.metadata().unwrap().len(), len);
        let mut actual = vec![0; data.len()];
        out.read_exact_at(&mut actual, 0).unwrap();
        assert_eq!(actual, data);
    }

    #[test]
    fn holes_cost_no_records() {
        let src = tempfile().unwrap();
        src.set_len(MIB).unwrap();
        let mut wire = Vec::new();
        write_disk(&mut wire, &src, MIB).unwrap();
        assert_eq!(&wire[1..], &MIB.to_le_bytes());
        assert_eq!(restore(&wire[1..], MIB).unwrap().metadata().unwrap().len(), MIB);
    }

    #[test]
    fn malformed_blocks_cannot_overlap_or_expand_past_the_approved_size() {
        let mut block = 0_u64.to_le_bytes().to_vec();
        write_bytes_entry(&mut block, EntryKind::Disk, EntryCompression::Gzip, b"abcd").unwrap();
        let mut wire = block.clone();
        wire.extend_from_slice(&block);
        wire.extend_from_slice(&4_u64.to_le_bytes());
        assert!(matches!(
            restore(&wire, 4),
            Err(StreamError::Bundle(BundleError::InvalidFormat))
        ));
        assert!(matches!(
            restore(&block, 3),
            Err(StreamError::Bundle(BundleError::TooLarge))
        ));
        assert!(restore(&block, 4).is_err());
        assert!(restore(&block, 5).is_err());
        for offset in [1, MIB, u64::MAX] {
            let mut bad = block.clone();
            bad[..8].copy_from_slice(&offset.to_le_bytes());
            bad.extend_from_slice(&4_u64.to_le_bytes());
            assert!(restore(&bad, 4).is_err());
        }
        let last = block.len() - 1;
        block[last] ^= 1;
        block.extend_from_slice(&4_u64.to_le_bytes());
        assert!(restore(&block, 4).is_err());
    }
}
