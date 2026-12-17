//! Minimal pure-Rust, zero-unsafe, read-only `SQLite3` B-tree reader for
//! inspecting Firefox/Camoufox `key4.db` and `logins.db` completely in memory.

use std::borrow::Cow;
use std::collections::BTreeSet;

use crate::sqlite_ddl::{TableDdl, parse_create_table};

#[path = "sqlite_pages.rs"]
mod pages;
#[path = "sqlite_record.rs"]
mod record;
#[path = "sqlite_wal.rs"]
mod wal;

pub use pages::SqlitePages;
use pages::{WalPages, header_page_size};
use record::{be_u16, be_u32, parse_record, read_varint};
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
    /// The table has more rows than the reader takes (`MAX_ROWS_PER_TABLE`):
    /// `rows` is the first part of it, not all of it.
    pub truncated: bool,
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
/// with the committed frames of an optional `-wal` sidecar over its pages.
#[must_use]
pub fn read_table_with_wal(db: &[u8], wal: Option<&[u8]>, table_name: &str) -> Option<SqlTable> {
    read_table_in(db, wal, table_name)
}

/// [`read_table_with_wal`] over pages from anywhere: a database's file is
/// read a page at a time, never whole.
#[must_use]
pub fn read_table_in<S: SqlitePages + ?Sized>(
    db: &S,
    wal: Option<&[u8]>,
    table_name: &str,
) -> Option<SqlTable> {
    let ctx = SqliteDb::open(db, wal)?;
    let Schema::Has(root, sql) = ctx.table(table_name)? else {
        return None;
    };
    let TableDdl { columns, rowid_alias } = parse_create_table(&sql);
    let (cells, truncated) = ctx.read_btree_table(root)?;
    let rows = cells
        .into_iter()
        .map(|(rowid, mut row)| {
            // An `INTEGER PRIMARY KEY` column is the rowid: its record holds NULL.
            if let Some(cell) = rowid_alias.and_then(|i| row.get_mut(i))
                && *cell == SqlValue::Null
            {
                *cell = SqlValue::Int(rowid);
            }
            row
        })
        .collect();
    Some(SqlTable {
        columns,
        rows,
        truncated,
    })
}

/// Whether the database (its `-wal` laid over it) has a table named
/// `table_name`; `None` when it is not a database this reads.
#[must_use]
pub fn has_table_in<S: SqlitePages + ?Sized>(db: &S, wal: Option<&[u8]>, table_name: &str) -> Option<bool> {
    Some(matches!(
        SqliteDb::open(db, wal)?.table(table_name)?,
        Schema::Has(..)
    ))
}

/// A table row as stored: its rowid and its record's values.
type Cell = (i64, Vec<SqlValue>);

/// A table in a schema: its root page and `CREATE TABLE`, or not there.
enum Schema {
    Has(u32, String),
    Lacks,
}

struct SqliteDb<'a, S: ?Sized = [u8]> {
    src: &'a S,
    wal: Option<WalPages<'a>>,
    page_size: usize,
    usable: usize,
}

impl<'a, S: SqlitePages + ?Sized> SqliteDb<'a, S> {
    /// The database in `src`, the committed pages of `wal` over it; its
    /// header from the sidecar's first page when that has it.
    fn open(src: &'a S, wal: Option<&'a [u8]>) -> Option<Self> {
        let head = src.bytes_at(0, HEADER_SIZE);
        let db_page_size = head.as_deref().and_then(header_page_size);
        let wal = wal
            .and_then(|w| wal::committed_pages(w, db_page_size))
            .map(|(pages, _)| pages);
        let header: Cow<'_, [u8]> = match wal.as_ref().and_then(|w| w.page(1)) {
            Some(first) => Cow::Borrowed(first),
            None => head?,
        };
        let page_size = header_page_size(&header)?;
        let reserved = usize::from(*header.get(20)?);
        let usable = page_size.checked_sub(reserved)?;
        if usable < 480 {
            return None;
        }
        Some(Self {
            src,
            wal,
            page_size,
            usable,
        })
    }

    fn page(&self, page_num: u32) -> Option<Cow<'a, [u8]>> {
        if let Some(page) = self.wal.as_ref().and_then(|w| w.page(page_num)) {
            return Some(Cow::Borrowed(page));
        }
        let idx = u64::from(page_num).checked_sub(1)?;
        let start = idx.checked_mul(u64::try_from(self.page_size).ok()?)?;
        self.src.bytes_at(start, self.page_size)
    }

    /// What the schema says of `table_name`; `None` when it cannot be read
    /// (or has more entries than are read, and the table is not among them).
    fn table(&self, table_name: &str) -> Option<Schema> {
        let (schema, truncated) = self.read_btree_table(1)?;
        for (_, row) in schema {
            let kind = row.first().and_then(SqlValue::as_text)?;
            let name = row.get(1).and_then(SqlValue::as_text)?;
            if kind.eq_ignore_ascii_case("table") && name.eq_ignore_ascii_case(table_name) {
                let root = row.get(3).and_then(SqlValue::as_u32)?;
                let sql = row.get(4).and_then(SqlValue::as_text).unwrap_or_default();
                return Some(Schema::Has(root, sql.to_owned()));
            }
        }
        (!truncated).then_some(Schema::Lacks)
    }

    /// The table's rows with their rowids, left to right, and whether rows
    /// were left unread at `MAX_ROWS_PER_TABLE`.
    fn read_btree_table(&self, root_page: u32) -> Option<(Vec<Cell>, bool)> {
        let mut out = Vec::new();
        let mut visited = BTreeSet::new();
        let mut stack = vec![root_page];
        let mut total_payload_bytes = 0usize;

        while let Some(page_num) = stack.pop() {
            if !visited.insert(page_num) || visited.len() > MAX_PAGES_VISITED {
                return None;
            }
            let page = self.page(page_num)?;
            let page = &page[..];
            let hdr_off = if page_num == 1 { HEADER_SIZE } else { 0 };
            let page_type = *page.get(hdr_off)?;
            let cell_count = usize::from(be_u16(page, hdr_off + 3)?);

            match page_type {
                PAGE_TABLE_LEAF => {
                    let ptrs_off = hdr_off + 8;
                    for i in 0..cell_count {
                        if out.len() == MAX_ROWS_PER_TABLE {
                            return Some((out, true));
                        }
                        let cell_off = usize::from(be_u16(page, ptrs_off + i * 2)?);
                        let remaining = MAX_TOTAL_PAYLOAD_BYTES.saturating_sub(total_payload_bytes);
                        let (rowid, payload) = self.read_leaf_cell(page_num, page, cell_off, remaining)?;
                        total_payload_bytes = total_payload_bytes.checked_add(payload.len())?;
                        if total_payload_bytes > MAX_TOTAL_PAYLOAD_BYTES {
                            return None;
                        }
                        out.push((rowid, parse_record(&payload)?));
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
        Some((out, false))
    }

    fn read_leaf_cell(
        &self,
        page_num: u32,
        page: &[u8],
        cell_off: usize,
        remaining_budget: usize,
    ) -> Option<(i64, Vec<u8>)> {
        let mut cursor = cell_off;
        let payload_len = usize::try_from(read_varint(page, &mut cursor)?).ok()?;
        if payload_len > MAX_PAYLOAD_BYTES || payload_len > remaining_budget {
            return None;
        }
        // A rowid is a 64-bit two's-complement integer stored as a varint.
        let rowid = read_varint(page, &mut cursor)?.cast_signed();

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
                let ov = &ov[..];
                next_page = be_u32(ov, 0)?;
                let take = (payload_len - payload.len()).min(self.usable - 4);
                payload.extend_from_slice(ov.get(4..4 + take)?);
            }
        }
        (payload.len() == payload_len).then_some((rowid, payload))
    }
}

#[cfg(test)]
#[path = "sqlite_read_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "sqlite_read_rowid_tests.rs"]
mod rowid_tests;
