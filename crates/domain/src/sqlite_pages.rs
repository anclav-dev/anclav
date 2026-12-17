//! Where a database's pages come from: bytes in memory, or the caller's own
//! file read by offset, so a database of any size is read a page at a time
//! (the reader stays pure: the caller does the reading). Committed pages of a
//! `-wal` sidecar lie over them.

use std::borrow::Cow;
use std::collections::BTreeMap;

use super::{HEADER_SIZE, SQLITE_MAGIC};

/// A database's bytes by offset.
pub trait SqlitePages {
    /// `len` bytes at `offset`; `None` when they are not all there.
    fn bytes_at(&self, offset: u64, len: usize) -> Option<Cow<'_, [u8]>>;
}

impl SqlitePages for [u8] {
    fn bytes_at(&self, offset: u64, len: usize) -> Option<Cow<'_, [u8]>> {
        let start = usize::try_from(offset).ok()?;
        self.get(start..start.checked_add(len)?).map(Cow::Borrowed)
    }
}

/// The committed pages of a `-wal` sidecar, by page number.
pub struct WalPages<'a> {
    pub page_size: usize,
    pub pages: BTreeMap<u32, &'a [u8]>,
}

impl<'a> WalPages<'a> {
    pub fn page(&self, page_num: u32) -> Option<&'a [u8]> {
        self.pages.get(&page_num).copied()
    }
}

/// The page size a database header (its first 100 bytes) names.
pub fn header_page_size(header: &[u8]) -> Option<usize> {
    if header.len() < HEADER_SIZE || &header[..16] != SQLITE_MAGIC {
        return None;
    }
    let raw_ps = u16::from_be_bytes([header[16], header[17]]);
    let page_size = if raw_ps == 1 { 65_536 } else { usize::from(raw_ps) };
    ((512..=65_536).contains(&page_size) && page_size.is_power_of_two()).then_some(page_size)
}
