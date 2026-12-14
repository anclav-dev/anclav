//! The UUID of the root filesystem on a profile's disk here (GPT, first
//! partition, ext4 superblock): the kernel's command line names it. The same
//! reading as `anclav-store-fs`'s `rootfs` (tested there), repeated because
//! the helper depends on nothing of ours.

use std::fmt::Write as _;
use std::io::{self, ErrorKind, Read, Seek, SeekFrom};

const SECTOR: u64 = 512;
const GPT_HEADER_LBA: u64 = 1;
const GPT_SIGNATURE: &[u8; 8] = b"EFI PART";
const GPT_ENTRIES_LBA_AT: usize = 72;
const GPT_ENTRY_FIRST_LBA_AT: u64 = 32;
const EXT4_SUPERBLOCK_AT: u64 = 1024;
const EXT4_MAGIC_AT: u64 = 0x38;
const EXT4_MAGIC: u16 = 0xef53;
const EXT4_UUID_AT: u64 = 0x68;

fn read_at<const N: usize>(disk: &mut (impl Read + Seek), offset: u64) -> io::Result<Option<[u8; N]>> {
    if let Err(e) = disk.seek(SeekFrom::Start(offset)) {
        return if e.kind() == ErrorKind::InvalidInput {
            Ok(None)
        } else {
            Err(e)
        };
    }
    let mut buf = [0u8; N];
    match disk.read_exact(&mut buf) {
        Ok(()) => Ok(Some(buf)),
        Err(e) if e.kind() == ErrorKind::UnexpectedEof => Ok(None),
        Err(e) => Err(e),
    }
}

fn u64_le(b: &[u8]) -> u64 {
    b.iter().rev().fold(0, |acc, &x| (acc << 8) | u64::from(x))
}

/// The ext4 UUID of the disk's first GPT partition; `None` when the disk has no
/// GPT, its offsets overflow or reach past EOF, or the partition is not ext4.
pub fn root_fs_uuid(disk: &mut (impl Read + Seek)) -> io::Result<Option<String>> {
    let Some(header) = read_at::<92>(disk, GPT_HEADER_LBA * SECTOR)? else {
        return Ok(None);
    };
    if &header[..GPT_SIGNATURE.len()] != GPT_SIGNATURE {
        return Ok(None);
    }
    let entries_lba = u64_le(&header[GPT_ENTRIES_LBA_AT..GPT_ENTRIES_LBA_AT + 8]);
    let Some(entries_off) = entries_lba
        .checked_mul(SECTOR)
        .and_then(|o| o.checked_add(GPT_ENTRY_FIRST_LBA_AT))
    else {
        return Ok(None);
    };
    let Some(first) = read_at::<8>(disk, entries_off)? else {
        return Ok(None);
    };
    let Some(superblock) = u64_le(&first)
        .checked_mul(SECTOR)
        .and_then(|o| o.checked_add(EXT4_SUPERBLOCK_AT))
    else {
        return Ok(None);
    };
    let Some(magic_off) = superblock.checked_add(EXT4_MAGIC_AT) else {
        return Ok(None);
    };
    let Some(magic) = read_at::<2>(disk, magic_off)? else {
        return Ok(None);
    };
    if u16::from_le_bytes(magic) != EXT4_MAGIC {
        return Ok(None);
    }
    let Some(uuid_off) = superblock.checked_add(EXT4_UUID_AT) else {
        return Ok(None);
    };
    let Some(u) = read_at::<16>(disk, uuid_off)? else {
        return Ok(None);
    };
    let mut out = String::with_capacity(36);
    for (i, b) in u.iter().enumerate() {
        if matches!(i, 4 | 6 | 8 | 10) {
            out.push('-');
        }
        let _ = write!(out, "{b:02x}");
    }
    Ok(Some(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn gpt_with_entries_lba(entries_lba: u64) -> Vec<u8> {
        let mut disk = vec![0u8; 4096];
        let hdr = usize::try_from(GPT_HEADER_LBA * SECTOR).unwrap();
        disk[hdr..hdr + 8].copy_from_slice(GPT_SIGNATURE);
        disk[hdr + GPT_ENTRIES_LBA_AT..hdr + GPT_ENTRIES_LBA_AT + 8]
            .copy_from_slice(&entries_lba.to_le_bytes());
        disk
    }

    #[test]
    fn crafted_gpt_entries_lba_overflow_or_eof_returns_none() {
        let mut overflow = Cursor::new(gpt_with_entries_lba(u64::MAX));
        assert_eq!(root_fs_uuid(&mut overflow).unwrap(), None);

        let mut beyond_eof = Cursor::new(gpt_with_entries_lba(1_000_000));
        assert_eq!(root_fs_uuid(&mut beyond_eof).unwrap(), None);

        let mut empty = Cursor::new(Vec::<u8>::new());
        assert_eq!(root_fs_uuid(&mut empty).unwrap(), None);
    }
}
