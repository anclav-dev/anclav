//! Reads the UUID of the root filesystem straight from a profile's disk image (GPT,
//! first partition, ext4 superblock), so the kernel command line always names what is
//! on the disk, even if provisioning changed it and the host never heard back.

use std::io::{self, Read, Seek, SeekFrom};

const SECTOR: u64 = 512;
const GPT_HEADER_LBA: u64 = 1;
const GPT_SIGNATURE: &[u8; 8] = b"EFI PART";
const GPT_ENTRIES_LBA_AT: usize = 72;
const GPT_ENTRY_FIRST_LBA_AT: u64 = 32;
const GPT_ENTRY_LAST_LBA_AT: u64 = 40;
const EXT4_SUPERBLOCK_AT: u64 = 1024;
const EXT4_MAGIC_AT: u64 = 0x38;
const EXT4_MAGIC: u16 = 0xef53;
const EXT4_UUID_AT: u64 = 0x68;

fn read_at<const N: usize>(disk: &mut (impl Read + Seek), offset: u64) -> io::Result<[u8; N]> {
    let mut buf = [0u8; N];
    disk.seek(SeekFrom::Start(offset))?;
    disk.read_exact(&mut buf)?;
    Ok(buf)
}

fn u64_le(b: &[u8]) -> u64 {
    b.iter().rev().fold(0, |acc, &x| (acc << 8) | u64::from(x))
}

/// Byte `(offset, length)` of the disk's first GPT partition; `None` when no valid GPT exists.
pub(crate) fn first_gpt_partition_bounds(disk: &mut (impl Read + Seek)) -> io::Result<Option<(u64, u64)>> {
    let read_opt = |d: &mut _, off: u64| -> io::Result<Option<[u8; 8]>> {
        match read_at::<8>(d, off) {
            Ok(b) => Ok(Some(b)),
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Ok(None),
            Err(e) => Err(e),
        }
    };
    let header: [u8; 92] = match read_at(disk, GPT_HEADER_LBA * SECTOR) {
        Ok(h) => h,
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    };
    if &header[..GPT_SIGNATURE.len()] != GPT_SIGNATURE {
        return Ok(None);
    }
    let entries_lba = u64_le(&header[GPT_ENTRIES_LBA_AT..GPT_ENTRIES_LBA_AT + 8]);
    let Some(entry_base) = entries_lba.checked_mul(SECTOR) else {
        return Ok(None);
    };
    let (Some(first_off), Some(last_off)) = (
        entry_base.checked_add(GPT_ENTRY_FIRST_LBA_AT),
        entry_base.checked_add(GPT_ENTRY_LAST_LBA_AT),
    ) else {
        return Ok(None);
    };
    let (Some(first), Some(last)) = (read_opt(disk, first_off)?, read_opt(disk, last_off)?) else {
        return Ok(None);
    };
    let first_lba = u64_le(&first);
    let last_lba = u64_le(&last);
    if first_lba == 0 || last_lba < first_lba {
        return Ok(None);
    }
    let Some(offset) = first_lba.checked_mul(SECTOR) else {
        return Ok(None);
    };
    let Some(sectors) = last_lba.checked_sub(first_lba).and_then(|s| s.checked_add(1)) else {
        return Ok(None);
    };
    let Some(len) = sectors.checked_mul(SECTOR) else {
        return Ok(None);
    };
    Ok(Some((offset, len)))
}

/// The ext4 UUID of the disk's first GPT partition; `None` when the disk has no GPT
/// or the partition is not ext4.
pub fn root_fs_uuid(disk: &mut (impl Read + Seek)) -> io::Result<Option<String>> {
    let Some((offset, _)) = first_gpt_partition_bounds(disk)? else {
        return Ok(None);
    };
    let Some(superblock) = offset.checked_add(EXT4_SUPERBLOCK_AT) else {
        return Ok(None);
    };
    let (Some(magic_off), Some(uuid_off)) = (
        superblock.checked_add(EXT4_MAGIC_AT),
        superblock.checked_add(EXT4_UUID_AT),
    ) else {
        return Ok(None);
    };
    let magic: [u8; 2] = read_at(disk, magic_off)?;
    if u16::from_le_bytes(magic) != EXT4_MAGIC {
        return Ok(None);
    }
    let u: [u8; 16] = read_at(disk, uuid_off)?;
    let h = anclav_domain::hex_encode(&u);
    Ok(Some(format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// A disk with a GPT whose first partition starts at sector 2048 and holds an
    /// ext4 superblock with the given UUID, the way image/builder lays it out.
    fn disk(uuid: [u8; 16], magic: u16) -> Cursor<Vec<u8>> {
        let part = 2048 * SECTOR;
        let mut d = vec![0u8; usize::try_from(part + 4096).unwrap()];
        let h = usize::try_from(SECTOR).unwrap();
        d[h..h + 8].copy_from_slice(GPT_SIGNATURE);
        d[h + GPT_ENTRIES_LBA_AT..h + GPT_ENTRIES_LBA_AT + 8].copy_from_slice(&2u64.to_le_bytes());
        let e = 2 * h + 32;
        d[e..e + 8].copy_from_slice(&2048u64.to_le_bytes());
        d[e + 8..e + 16].copy_from_slice(&2055u64.to_le_bytes());
        let sb = usize::try_from(part + EXT4_SUPERBLOCK_AT).unwrap();
        d[sb + 0x38..sb + 0x3a].copy_from_slice(&magic.to_le_bytes());
        d[sb + 0x68..sb + 0x78].copy_from_slice(&uuid);
        Cursor::new(d)
    }

    #[test]
    fn reads_the_uuid_the_guest_wrote() {
        let uuid = [
            0x5b, 0x1d, 0x2e, 0x3f, 0x4a, 0x5b, 0x4c, 0x6d, 0x8e, 0x7f, 0x9a, 0x0b, 0x1c, 0x2d, 0x3e, 0x4f,
        ];
        assert_eq!(
            root_fs_uuid(&mut disk(uuid, EXT4_MAGIC)).unwrap().as_deref(),
            Some("5b1d2e3f-4a5b-4c6d-8e7f-9a0b1c2d3e4f")
        );
    }

    #[test]
    fn a_disk_without_gpt_or_ext4_has_no_uuid() {
        assert_eq!(root_fs_uuid(&mut disk([1; 16], 0x1234)).unwrap(), None);
        assert_eq!(root_fs_uuid(&mut Cursor::new(vec![0u8; 8192])).unwrap(), None);
    }
}
