//! Minimal pure-Rust, zero-unsafe, read-only `SQLite3` B-tree reader for
//! inspecting Firefox/Camoufox `key4.db` and `logins.db` completely in memory.

use std::collections::BTreeSet;

use crate::sqlite_ddl::parse_create_table_columns;

#[path = "sqlite_wal.rs"]
mod wal;

pub use wal::apply_wal;

const SQLITE_MAGIC: &[u8; 16] = b"SQLite format 3\0";
const HEADER_SIZE: usize = 100;
const PAGE_TABLE_INTERIOR: u8 = 0x05;
const PAGE_TABLE_LEAF: u8 = 0x0d;
/// Caps traversal so corrupted/malicious guest DBs cannot loop or OOM.
const MAX_PAGES_VISITED: usize = 4096;
const MAX_ROWS_PER_TABLE: usize = 4096;
const MAX_OVERFLOW_HOPS: usize = 512;
const MAX_PAYLOAD_BYTES: usize = 512 * 1024;
const MAX_TOTAL_PAYLOAD_BYTES: usize = 4 * 1024 * 1024;
const MAX_STACK_LEN: usize = MAX_PAGES_VISITED * 2;

/// Column value extracted from a `SQLite3` record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SqlValue {
    Null,
    Int(i64),
    Blob(Vec<u8>),
    Text(String),
    Other,
}

impl SqlValue {
    #[must_use]
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub(crate) fn as_blob(&self) -> Option<&[u8]> {
        match self {
            Self::Blob(b) => Some(b.as_slice()),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Int(n) => Some(*n),
            _ => None,
        }
    }

    pub(crate) fn as_u32(&self) -> Option<u32> {
        match self {
            Self::Int(n) => u32::try_from(*n).ok(),
            _ => None,
        }
    }
}

/// One table extracted from an in-memory `SQLite3` database.
#[derive(Debug, Clone)]
pub struct SqlTable {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<SqlValue>>,
}

impl SqlTable {
    #[must_use]
    pub fn col_index(&self, name: &str) -> Option<usize> {
        self.columns.iter().position(|c| c.eq_ignore_ascii_case(name))
    }
}

/// Reads all rows and declared column names of `table_name` from `db` bytes.
#[must_use]
pub fn read_table(db: &[u8], table_name: &str) -> Option<SqlTable> {
    read_table_with_wal(db, None, table_name)
}

/// Reads all rows and declared column names of `table_name` from `db` bytes,
/// replaying committed frames from an optional `-wal` sidecar in memory first.
#[must_use]
pub fn read_table_with_wal(db: &[u8], wal: Option<&[u8]>, table_name: &str) -> Option<SqlTable> {
    let merged = wal.and_then(|w| apply_wal(db, w));
    let effective = merged.as_deref().unwrap_or(db);
    let ctx = SqliteDb::parse(effective)?;
    let master_rows = ctx.read_btree_table(1)?;
    for row in master_rows {
        let kind = row.first().and_then(SqlValue::as_text)?;
        let name = row.get(1).and_then(SqlValue::as_text)?;
        if kind.eq_ignore_ascii_case("table") && name.eq_ignore_ascii_case(table_name) {
            let root = row.get(3).and_then(SqlValue::as_u32)?;
            let sql = row.get(4).and_then(SqlValue::as_text).unwrap_or_default();
            let columns = parse_create_table_columns(sql);
            let rows = ctx.read_btree_table(root)?;
            return Some(SqlTable { columns, rows });
        }
    }
    None
}

struct SqliteDb<'a> {
    data: &'a [u8],
    page_size: usize,
    usable: usize,
}

impl<'a> SqliteDb<'a> {
    fn parse(data: &'a [u8]) -> Option<Self> {
        if data.len() < HEADER_SIZE || &data[..16] != SQLITE_MAGIC {
            return None;
        }
        let raw_ps = u16::from_be_bytes([data[16], data[17]]);
        let page_size = if raw_ps == 1 { 65_536 } else { usize::from(raw_ps) };
        if !(512..=65_536).contains(&page_size) || !page_size.is_power_of_two() {
            return None;
        }
        let reserved = usize::from(data[20]);
        let usable = page_size.checked_sub(reserved)?;
        if usable < 480 {
            return None;
        }
        Some(Self {
            data,
            page_size,
            usable,
        })
    }

    fn page(&self, page_num: u32) -> Option<&'a [u8]> {
        let idx = usize::try_from(page_num).ok()?.checked_sub(1)?;
        let start = idx.checked_mul(self.page_size)?;
        let end = start.checked_add(self.page_size)?;
        self.data.get(start..end)
    }

    fn read_btree_table(&self, root_page: u32) -> Option<Vec<Vec<SqlValue>>> {
        let mut out = Vec::new();
        let mut visited = BTreeSet::new();
        let mut stack = vec![root_page];
        let mut total_payload_bytes = 0usize;

        while let Some(page_num) = stack.pop() {
            if out.len() >= MAX_ROWS_PER_TABLE {
                break;
            }
            if !visited.insert(page_num) || visited.len() > MAX_PAGES_VISITED {
                return None;
            }
            let page = self.page(page_num)?;
            let hdr_off = if page_num == 1 { HEADER_SIZE } else { 0 };
            let page_type = *page.get(hdr_off)?;
            let cell_count = usize::from(be_u16(page, hdr_off + 3)?);

            match page_type {
                PAGE_TABLE_LEAF => {
                    let ptrs_off = hdr_off + 8;
                    for i in 0..cell_count {
                        if out.len() >= MAX_ROWS_PER_TABLE {
                            break;
                        }
                        let cell_off = usize::from(be_u16(page, ptrs_off + i * 2)?);
                        let remaining = MAX_TOTAL_PAYLOAD_BYTES.saturating_sub(total_payload_bytes);
                        let payload = self.read_leaf_cell(page_num, page, cell_off, remaining)?;
                        total_payload_bytes = total_payload_bytes.checked_add(payload.len())?;
                        if total_payload_bytes > MAX_TOTAL_PAYLOAD_BYTES {
                            return None;
                        }
                        out.push(parse_record(&payload)?);
                    }
                    if out.len() >= MAX_ROWS_PER_TABLE {
                        break;
                    }
                }
                PAGE_TABLE_INTERIOR => {
                    if stack.len().saturating_add(cell_count).saturating_add(1) > MAX_STACK_LEN {
                        return None;
                    }
                    let right_child = be_u32(page, hdr_off + 8)?;
                    // Push right-to-left so left-most cells are popped first.
                    stack.push(right_child);
                    let ptrs_off = hdr_off + 12;
                    for i in (0..cell_count).rev() {
                        let cell_off = usize::from(be_u16(page, ptrs_off + i * 2)?);
                        stack.push(be_u32(page, cell_off)?);
                    }
                }
                _ => return None,
            }
        }
        Some(out)
    }

    fn read_leaf_cell(
        &self,
        page_num: u32,
        page: &[u8],
        cell_off: usize,
        remaining_budget: usize,
    ) -> Option<Vec<u8>> {
        let mut cursor = cell_off;
        let payload_len = usize::try_from(read_varint(page, &mut cursor)?).ok()?;
        if payload_len > MAX_PAYLOAD_BYTES || payload_len > remaining_budget {
            return None;
        }
        let _rowid = read_varint(page, &mut cursor)?;

        let max_local = self.usable.checked_sub(35)?;
        let min_local = ((self.usable - 12) * 32 / 255).checked_sub(23)?;
        let local_len = if payload_len <= max_local {
            payload_len
        } else {
            let k = min_local + ((payload_len - min_local) % (self.usable - 4));
            if k <= max_local { k } else { min_local }
        };

        let mut payload = Vec::with_capacity(payload_len);
        let inline = page.get(cursor..cursor.checked_add(local_len)?)?;
        payload.extend_from_slice(inline);
        cursor += local_len;

        if payload.len() < payload_len {
            let mut next_page = be_u32(page, cursor)?;
            let mut seen_overflow = BTreeSet::new();
            seen_overflow.insert(page_num);
            let mut hops = 0;
            while payload.len() < payload_len && next_page != 0 {
                if !seen_overflow.insert(next_page) {
                    return None;
                }
                hops += 1;
                if hops > MAX_OVERFLOW_HOPS {
                    return None;
                }
                let ov = self.page(next_page)?;
                next_page = u32::from_be_bytes([ov[0], ov[1], ov[2], ov[3]]);
                let take = (payload_len - payload.len()).min(self.usable - 4);
                payload.extend_from_slice(ov.get(4..4 + take)?);
            }
        }
        if payload.len() == payload_len {
            Some(payload)
        } else {
            None
        }
    }
}

fn read_varint(buf: &[u8], pos: &mut usize) -> Option<u64> {
    let mut val = 0u64;
    for i in 0..9 {
        let b = *buf.get(*pos)?;
        *pos += 1;
        if i == 8 {
            val = (val << 8) | u64::from(b);
            return Some(val);
        }
        val = (val << 7) | u64::from(b & 0x7f);
        if b & 0x80 == 0 {
            return Some(val);
        }
    }
    Some(val)
}

fn parse_record(payload: &[u8]) -> Option<Vec<SqlValue>> {
    let mut hdr_pos = 0;
    let hdr_len = usize::try_from(read_varint(payload, &mut hdr_pos)?).ok()?;
    if hdr_len > payload.len() || hdr_len < hdr_pos {
        return None;
    }
    let mut serials = Vec::new();
    while hdr_pos < hdr_len {
        serials.push(read_varint(payload, &mut hdr_pos)?);
    }

    let mut body_pos = hdr_len;
    let mut cols = Vec::with_capacity(serials.len());
    for st in serials {
        let val = match st {
            0 => SqlValue::Null,
            1 => SqlValue::Int(read_signed_be(payload, &mut body_pos, 1)?),
            2 => SqlValue::Int(read_signed_be(payload, &mut body_pos, 2)?),
            3 => SqlValue::Int(read_signed_be(payload, &mut body_pos, 3)?),
            4 => SqlValue::Int(read_signed_be(payload, &mut body_pos, 4)?),
            5 => SqlValue::Int(read_signed_be(payload, &mut body_pos, 6)?),
            6 => SqlValue::Int(read_signed_be(payload, &mut body_pos, 8)?),
            7 => {
                body_pos = body_pos.checked_add(8)?;
                if body_pos > payload.len() {
                    return None;
                }
                SqlValue::Other
            }
            8 => SqlValue::Int(0),
            9 => SqlValue::Int(1),
            n if n >= 12 && n % 2 == 0 => {
                let len = usize::try_from((n - 12) / 2).ok()?;
                let slice = payload.get(body_pos..body_pos.checked_add(len)?)?;
                body_pos += len;
                SqlValue::Blob(slice.to_vec())
            }
            n if n >= 13 && n % 2 == 1 => {
                let len = usize::try_from((n - 13) / 2).ok()?;
                let slice = payload.get(body_pos..body_pos.checked_add(len)?)?;
                body_pos += len;
                SqlValue::Text(String::from_utf8_lossy(slice).into_owned())
            }
            _ => return None,
        };
        cols.push(val);
    }
    Some(cols)
}

fn read_signed_be(buf: &[u8], pos: &mut usize, width: usize) -> Option<i64> {
    let slice = buf.get(*pos..pos.checked_add(width)?)?;
    *pos += width;
    let sign_extend = (slice[0] & 0x80) != 0;
    let mut acc: u64 = if sign_extend { u64::MAX } else { 0 };
    for &b in slice {
        acc = (acc << 8) | u64::from(b);
    }
    Some(acc.cast_signed())
}

fn be_u16(buf: &[u8], off: usize) -> Option<u16> {
    let s = buf.get(off..off.checked_add(2)?)?;
    Some(u16::from_be_bytes([s[0], s[1]]))
}

fn be_u32(buf: &[u8], off: usize) -> Option<u32> {
    let s = buf.get(off..off.checked_add(4)?)?;
    Some(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

#[cfg(test)]
#[path = "sqlite_read_tests.rs"]
mod tests;
