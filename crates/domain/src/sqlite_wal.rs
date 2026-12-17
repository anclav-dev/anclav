//! Pure-Rust, zero-unsafe `SQLite3` Write-Ahead Log (`-wal`) frame replay.
//!
//! Validates WAL header magic/version/checksums, verifies per-frame salts and
//! cumulative checksums, applies only committed transactions (`db_size > 0`),
//! ignores trailing uncommitted or stale-salt frames, and bounds memory usage.

use std::collections::BTreeMap;

use super::pages::WalPages;
use super::{HEADER_SIZE, SQLITE_MAGIC};

const WAL_MAGIC_LE: u32 = 0x377f_0682;
const WAL_MAGIC_BE: u32 = 0x377f_0683;
const WAL_FORMAT_VERSION: u32 = 3_007_000;
const WAL_HEADER_SIZE: usize = 32;
const WAL_FRAME_HEADER_SIZE: usize = 24;
const MAX_WAL_FRAMES: usize = 4096;
const MAX_MERGED_DB_BYTES: usize = 16 * 1024 * 1024;

/// Replays committed frames from a `SQLite3` `-wal` sidecar onto `db` bytes,
/// returning a standalone merged database image when at least one valid
/// committed transaction was present in `wal`.
///
/// Returns `None` if `wal` is empty, corrupt, has no committed frames, or does
/// not match `db`'s page size (callers should fall back to `db` as-is).
#[must_use]
pub fn apply_wal(db: &[u8], wal: &[u8]) -> Option<Vec<u8>> {
    let db_page_size = if db.is_empty() {
        None
    } else {
        if db.len() < HEADER_SIZE || &db[..16] != SQLITE_MAGIC {
            return None;
        }
        let raw_ps = u16::from_be_bytes([db[16], db[17]]);
        Some(if raw_ps == 1 { 65_536 } else { usize::from(raw_ps) })
    };
    let (frames, target_pages) = committed_pages(wal, db_page_size)?;
    let page_size = frames.page_size;
    let target_pages = usize::try_from(target_pages).ok()?;
    let target_len = target_pages.checked_mul(page_size)?;
    if target_len > MAX_MERGED_DB_BYTES {
        return None;
    }

    let mut out = vec![0u8; target_len];
    let copy_len = db.len().min(target_len);
    out[..copy_len].copy_from_slice(&db[..copy_len]);
    for (pno, page_data) in frames.pages {
        let idx = usize::try_from(pno).ok()?.checked_sub(1)?;
        let start = idx.checked_mul(page_size)?;
        let end = start.checked_add(page_size)?;
        out.get_mut(start..end)?.copy_from_slice(page_data);
    }
    if out.len() < HEADER_SIZE || &out[..16] != SQLITE_MAGIC {
        return None;
    }
    Some(out)
}

/// The committed pages of `wal` and the database's page count after them;
/// `None` when it is empty, corrupt, has nothing committed, or its page size
/// is not `db_page_size` (when the database has one).
pub(super) fn committed_pages(wal: &[u8], db_page_size: Option<usize>) -> Option<(WalPages<'_>, u32)> {
    if wal.len() < WAL_HEADER_SIZE {
        return None;
    }
    let big_endian = match read_be_u32(wal, 0)? {
        WAL_MAGIC_LE => false,
        WAL_MAGIC_BE => true,
        _ => return None,
    };
    if read_be_u32(wal, 4)? != WAL_FORMAT_VERSION {
        return None;
    }
    let page_size = usize::try_from(read_be_u32(wal, 8)?).ok()?;
    if !(512..=65_536).contains(&page_size) || !page_size.is_power_of_two() {
        return None;
    }
    if db_page_size.is_some_and(|db| db != page_size) {
        return None;
    }

    let hdr_salt1 = read_be_u32(wal, 16)?;
    let hdr_salt2 = read_be_u32(wal, 20)?;
    let hdr_csum = (read_be_u32(wal, 24)?, read_be_u32(wal, 28)?);
    if wal_checksum(&wal[..24], big_endian, (0, 0)) != hdr_csum {
        return None;
    }

    let mut running = hdr_csum;
    let mut committed: BTreeMap<u32, &[u8]> = BTreeMap::new();
    let mut pending: Vec<(u32, &[u8])> = Vec::new();
    let mut committed_db_pages: Option<u32> = None;
    let mut off = WAL_HEADER_SIZE;

    for _ in 0..MAX_WAL_FRAMES {
        let Some(frame_hdr) = wal.get(off..off.checked_add(WAL_FRAME_HEADER_SIZE)?) else {
            break;
        };
        let page_start = off + WAL_FRAME_HEADER_SIZE;
        let Some(page_end) = page_start.checked_add(page_size) else {
            break;
        };
        let Some(page_data) = wal.get(page_start..page_end) else {
            break;
        };

        let page_num = read_be_u32(frame_hdr, 0)?;
        let db_size = read_be_u32(frame_hdr, 4)?;
        let salt1 = read_be_u32(frame_hdr, 8)?;
        let salt2 = read_be_u32(frame_hdr, 12)?;
        let expected_csum = (read_be_u32(frame_hdr, 16)?, read_be_u32(frame_hdr, 20)?);

        if page_num == 0 || salt1 != hdr_salt1 || salt2 != hdr_salt2 {
            break;
        }
        let step1 = wal_checksum(&frame_hdr[..8], big_endian, running);
        let step2 = wal_checksum(page_data, big_endian, step1);
        if step2 != expected_csum {
            break;
        }
        running = step2;
        pending.push((page_num, page_data));

        if db_size > 0 {
            committed_db_pages = Some(db_size);
            for (pno, data) in pending.drain(..) {
                committed.insert(pno, data);
            }
            committed.retain(|&pno, _| pno <= db_size);
        }
        off = page_end;
    }

    let target_pages = committed_db_pages?;
    if committed.is_empty() || target_pages == 0 {
        return None;
    }
    Some((
        WalPages {
            page_size,
            pages: committed,
        },
        target_pages,
    ))
}

fn wal_checksum(data: &[u8], big_endian: bool, init: (u32, u32)) -> (u32, u32) {
    let (mut s0, mut s1) = init;
    for chunk in data.chunks_exact(8) {
        let (x0, x1) = if big_endian {
            (
                u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]),
                u32::from_be_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]),
            )
        } else {
            (
                u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]),
                u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]),
            )
        };
        s0 = s0.wrapping_add(x0).wrapping_add(s1);
        s1 = s1.wrapping_add(x1).wrapping_add(s0);
    }
    (s0, s1)
}

fn read_be_u32(buf: &[u8], off: usize) -> Option<u32> {
    let s = buf.get(off..off.checked_add(4)?)?;
    Some(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}
