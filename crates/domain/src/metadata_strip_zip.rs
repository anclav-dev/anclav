//! Hardened pure-Rust ZIP central-directory parser used by the OOXML metadata
//! scrubber. Rejects multi-disk archives, ZIP64, encryption, LFH/CD mismatches,
//! out-of-bounds spans, and overlapping entry ranges.

use crate::zip_read::{
    self, ZIP_CD_FIXED_BYTES, ZIP_CD_SIG, ZIP_EOCD_FIXED_BYTES, ZIP_EOCD_SIG, ZIP_LFH_FIXED_BYTES,
    ZIP_LFH_SIG, ZipCdRecord, find_eocd, parse_cd_entries, read_lfh_from_slice,
};

pub(super) const LFH_SIG: u32 = ZIP_LFH_SIG;
pub(super) const CD_SIG: u32 = ZIP_CD_SIG;
pub(super) const EOCD_SIG: u32 = ZIP_EOCD_SIG;
pub(super) const LFH_FIXED_BYTES: usize = ZIP_LFH_FIXED_BYTES;
pub(super) const CD_FIXED_BYTES: usize = ZIP_CD_FIXED_BYTES;
pub(super) const EOCD_FIXED_BYTES: usize = ZIP_EOCD_FIXED_BYTES;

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
    if archive.len() < ZIP_LFH_FIXED_BYTES || zip_read::u32_le(archive, 0)? != LFH_SIG {
        return None;
    }
    let eocd = find_eocd(archive)?;
    if eocd.disk_num != 0 || eocd.cd_disk != 0 || eocd.disk_entries != eocd.total_entries {
        return None;
    }
    if eocd.total_entries == 0 || eocd.total_entries == ZIP64_U16 {
        return None;
    }
    let count = usize::from(eocd.total_entries);
    if count > MAX_ENTRIES || eocd.cd_size == ZIP64_U32 || eocd.cd_offset == ZIP64_U32 {
        return None;
    }
    let cd_size = usize::try_from(eocd.cd_size).ok()?;
    let cd_offset = usize::try_from(eocd.cd_offset).ok()?;
    let cd_end = cd_offset.checked_add(cd_size)?;
    if cd_end > eocd.eocd_offset {
        return None;
    }

    let (records, parsed_len) = parse_cd_entries(&archive[cd_offset..cd_end], count).ok()?;
    if parsed_len != cd_size {
        return None;
    }

    let mut entries = Vec::with_capacity(count);
    let mut spans = Vec::with_capacity(count);
    for rec in records {
        let (entry, span) = build_ooxml_entry(archive, rec, cd_offset)?;
        entries.push(entry);
        spans.push(span);
    }
    spans.sort_unstable_by_key(|&(start, _)| start);
    if spans.windows(2).any(|w| w[0].1 > w[1].0) {
        return None;
    }
    Some(entries)
}

fn build_ooxml_entry<'a>(
    archive: &'a [u8],
    rec: ZipCdRecord<'a>,
    cd_offset: usize,
) -> Option<(ZipEntry<'a>, (usize, usize))> {
    if rec.flags & FLAG_ENCRYPTION_MASK != 0
        || rec.disk_start != 0
        || rec.comp_size == ZIP64_U32
        || rec.uncomp_size == ZIP64_U32
        || rec.local_offset == ZIP64_U32
    {
        return None;
    }
    let local_off = usize::try_from(rec.local_offset).ok()?;
    let comp_len = usize::try_from(rec.comp_size).ok()?;
    let lfh = read_lfh_from_slice(archive, local_off, comp_len).ok()?;
    if lfh.header.flags & FLAG_ENCRYPTION_MASK != 0 || lfh.name != rec.name {
        return None;
    }
    let data_end = usize::try_from(lfh.header.data_start)
        .ok()?
        .checked_add(comp_len)?;
    if data_end > cd_offset {
        return None;
    }

    let entry = ZipEntry {
        version_made_by: rec.version_made_by,
        version_needed: rec.version_needed,
        flags: rec.flags,
        method: rec.method,
        mod_time: rec.mod_time,
        mod_date: rec.mod_date,
        crc32: rec.crc32,
        comp_size: rec.comp_size,
        uncomp_size: rec.uncomp_size,
        int_attrs: rec.int_attrs,
        ext_attrs: rec.ext_attrs,
        name: rec.name,
        cd_extra: rec.extra,
        comment: rec.comment,
        lfh_version: lfh.header.version_needed,
        lfh_extra: lfh.extra,
        raw_data: lfh.raw_data,
        replacement: None,
    };
    Some((entry, (local_off, data_end)))
}
