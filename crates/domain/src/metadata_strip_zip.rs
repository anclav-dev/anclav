//! Hardened pure-Rust ZIP central-directory parser used by the OOXML metadata
//! scrubber. Rejects multi-disk archives, ZIP64, encryption, LFH/CD mismatches,
//! out-of-bounds spans, and overlapping entry ranges.

pub(super) const LFH_SIG: u32 = 0x0403_4b50;
pub(super) const CD_SIG: u32 = 0x0201_4b50;
pub(super) const EOCD_SIG: u32 = 0x0605_4b50;

pub(super) const LFH_FIXED_BYTES: usize = 30;
pub(super) const CD_FIXED_BYTES: usize = 46;
pub(super) const EOCD_FIXED_BYTES: usize = 22;
const EOCD_COMMENT_MAX: usize = 65_535;

const ZIP64_U16: u16 = 0xFFFF;
const ZIP64_U32: u32 = 0xFFFF_FFFF;
const FLAG_ENCRYPTION_MASK: u16 = 0x0001 | 0x0040 | 0x2000;
/// Upper bound on archive entries to avoid pathological central directories.
const MAX_ENTRIES: usize = 16_384;

pub(super) struct ZipEntry<'a> {
    pub(super) version_made_by: u16,
    pub(super) version_needed: u16,
    pub(super) flags: u16,
    pub(super) method: u16,
    pub(super) mod_time: u16,
    pub(super) mod_date: u16,
    pub(super) crc32: u32,
    pub(super) comp_size: u32,
    pub(super) uncomp_size: u32,
    pub(super) int_attrs: u16,
    pub(super) ext_attrs: u32,
    pub(super) name: &'a [u8],
    pub(super) cd_extra: &'a [u8],
    pub(super) comment: &'a [u8],
    pub(super) lfh_version: u16,
    pub(super) lfh_extra: &'a [u8],
    pub(super) raw_data: &'a [u8],
    pub(super) replacement: Option<RewrittenPayload>,
}

pub(super) struct RewrittenPayload {
    pub(super) compressed: Vec<u8>,
    pub(super) crc32: u32,
    pub(super) uncomp_size: u32,
}

pub(super) fn parse_zip(archive: &[u8]) -> Option<Vec<ZipEntry<'_>>> {
    if archive.len() < LFH_FIXED_BYTES || u32_le(archive, 0)? != LFH_SIG {
        return None;
    }
    let eocd = find_eocd(archive)?;
    let disk_num = u16_le(archive, eocd + 4)?;
    let cd_disk = u16_le(archive, eocd + 6)?;
    let disk_entries = u16_le(archive, eocd + 8)?;
    let total_entries = u16_le(archive, eocd + 10)?;
    if disk_num != 0 || cd_disk != 0 || disk_entries != total_entries {
        return None;
    }
    if total_entries == 0 || total_entries == ZIP64_U16 {
        return None;
    }
    let count = usize::from(total_entries);
    if count > MAX_ENTRIES {
        return None;
    }
    let cd_size_u32 = u32_le(archive, eocd + 12)?;
    let cd_offset_u32 = u32_le(archive, eocd + 16)?;
    if cd_size_u32 == ZIP64_U32 || cd_offset_u32 == ZIP64_U32 {
        return None;
    }
    let cd_size = usize::try_from(cd_size_u32).ok()?;
    let cd_offset = usize::try_from(cd_offset_u32).ok()?;
    let cd_end = cd_offset.checked_add(cd_size)?;
    if cd_end > eocd {
        return None;
    }

    let mut at = cd_offset;
    let mut entries = Vec::with_capacity(count);
    let mut spans = Vec::with_capacity(count);
    for _ in 0..count {
        let (entry, next, span) = parse_cd_entry(archive, at, cd_offset, cd_end)?;
        entries.push(entry);
        spans.push(span);
        at = next;
    }
    if at != cd_end {
        return None;
    }
    spans.sort_unstable_by_key(|&(start, _)| start);
    if spans.windows(2).any(|w| w[0].1 > w[1].0) {
        return None;
    }
    Some(entries)
}

fn parse_cd_entry(
    archive: &[u8],
    at: usize,
    cd_offset: usize,
    cd_end: usize,
) -> Option<(ZipEntry<'_>, usize, (usize, usize))> {
    if at.checked_add(CD_FIXED_BYTES)? > cd_end || u32_le(archive, at)? != CD_SIG {
        return None;
    }
    let flags = u16_le(archive, at + 8)?;
    let comp_size = u32_le(archive, at + 20)?;
    let uncomp_size = u32_le(archive, at + 24)?;
    let disk_start = u16_le(archive, at + 34)?;
    let local_offset_u32 = u32_le(archive, at + 42)?;
    if flags & FLAG_ENCRYPTION_MASK != 0
        || disk_start != 0
        || comp_size == ZIP64_U32
        || uncomp_size == ZIP64_U32
        || local_offset_u32 == ZIP64_U32
    {
        return None;
    }

    let name_start = at + CD_FIXED_BYTES;
    let name_end = name_start.checked_add(usize::from(u16_le(archive, at + 28)?))?;
    let extra_end = name_end.checked_add(usize::from(u16_le(archive, at + 30)?))?;
    let next = extra_end.checked_add(usize::from(u16_le(archive, at + 32)?))?;
    if next > cd_end {
        return None;
    }
    let cd_name = &archive[name_start..name_end];

    let local_off = usize::try_from(local_offset_u32).ok()?;
    let lfh_end = local_off.checked_add(LFH_FIXED_BYTES)?;
    if lfh_end > cd_offset || u32_le(archive, local_off)? != LFH_SIG {
        return None;
    }
    if u16_le(archive, local_off + 6)? & FLAG_ENCRYPTION_MASK != 0 {
        return None;
    }
    let lfh_extra_start = lfh_end.checked_add(usize::from(u16_le(archive, local_off + 26)?))?;
    if lfh_extra_start > cd_offset || &archive[lfh_end..lfh_extra_start] != cd_name {
        return None;
    }
    let data_start = lfh_extra_start.checked_add(usize::from(u16_le(archive, local_off + 28)?))?;
    let data_end = data_start.checked_add(usize::try_from(comp_size).ok()?)?;
    if data_end > cd_offset {
        return None;
    }

    let entry = ZipEntry {
        version_made_by: u16_le(archive, at + 4)?,
        version_needed: u16_le(archive, at + 6)?,
        flags,
        method: u16_le(archive, at + 10)?,
        mod_time: u16_le(archive, at + 12)?,
        mod_date: u16_le(archive, at + 14)?,
        crc32: u32_le(archive, at + 16)?,
        comp_size,
        uncomp_size,
        int_attrs: u16_le(archive, at + 36)?,
        ext_attrs: u32_le(archive, at + 38)?,
        name: cd_name,
        cd_extra: &archive[name_end..extra_end],
        comment: &archive[extra_end..next],
        lfh_version: u16_le(archive, local_off + 4)?,
        lfh_extra: &archive[lfh_extra_start..data_start],
        raw_data: &archive[data_start..data_end],
        replacement: None,
    };
    Some((entry, next, (local_off, data_end)))
}

fn find_eocd(archive: &[u8]) -> Option<usize> {
    if archive.len() < EOCD_FIXED_BYTES {
        return None;
    }
    let min = archive.len().saturating_sub(EOCD_FIXED_BYTES + EOCD_COMMENT_MAX);
    let mut i = archive.len() - EOCD_FIXED_BYTES;
    loop {
        if u32_le(archive, i) == Some(EOCD_SIG) {
            let comment_len = usize::from(u16_le(archive, i + 20)?);
            if i + EOCD_FIXED_BYTES + comment_len == archive.len() {
                return Some(i);
            }
        }
        if i == min {
            return None;
        }
        i -= 1;
    }
}

fn u16_le(buf: &[u8], at: usize) -> Option<u16> {
    let slice: [u8; 2] = buf.get(at..at + 2)?.try_into().ok()?;
    Some(u16::from_le_bytes(slice))
}

fn u32_le(buf: &[u8], at: usize) -> Option<u32> {
    let slice: [u8; 4] = buf.get(at..at + 4)?.try_into().ok()?;
    Some(u32::from_le_bytes(slice))
}
