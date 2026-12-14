//! The person's own fonts for a Windows or macOS persona (ADR 0013): the family
//! names a font file holds, read from its `name` table, and what of a system's
//! set the fonts given hold. Nothing is shipped or fetched: the fonts come from
//! the person's computer (macOS) or a folder they choose (Windows).

use serde::Serialize;

use super::settings::FontSystem;
use super::tables::fonts_of;

/// A collection holds at most this many fonts, a `name` table this many
/// records, and a name this many bytes; past them a file is not read as a font.
const FONTS_MAX: u32 = 256;
const NAMES_MAX: u16 = 4096;
const NAME_BYTES_MAX: u16 = 1024;
/// The name IDs of a family: the legacy one (four styles to a family) and the
/// typographic one.
const FAMILY_IDS: [u16; 2] = [1, 16];

/// The family names a TrueType or OpenType font, or a collection of them,
/// holds, each once and in the order read; `None` when it is not one. `read`
/// gives `len` bytes at an offset of the file, or `None` past its end.
pub fn font_families(read: &mut dyn FnMut(u64, usize) -> Option<Vec<u8>>) -> Option<Vec<String>> {
    let head = read(0, 12)?;
    let offsets: Vec<u64> = match &head[..4] {
        b"ttcf" => {
            let n = be32(&head, 8)?;
            if n == 0 || n > FONTS_MAX {
                return None;
            }
            let table = read(12, usize::try_from(n).ok()? * 4)?;
            (0..usize::try_from(n).ok()?)
                .map(|i| be32(&table, i * 4).map(u64::from))
                .collect::<Option<_>>()?
        }
        [0, 1, 0, 0] | b"OTTO" | b"true" => vec![0],
        _ => return None,
    };
    let mut names = Vec::new();
    for at in offsets {
        for name in families_at(read, at)? {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    Some(names)
}

/// The family names of the font whose table directory is at `at`.
fn families_at(read: &mut dyn FnMut(u64, usize) -> Option<Vec<u8>>, at: u64) -> Option<Vec<String>> {
    let dir = read(at, 12)?;
    let tables = be16(&dir, 4)?;
    let records = read(at + 12, usize::from(tables) * 16)?;
    let name_at = records
        .chunks_exact(16)
        .find(|r| &r[..4] == b"name")
        .and_then(|r| be32(r, 8))?;
    let name_at = u64::from(name_at);
    let header = read(name_at, 6)?;
    let count = be16(&header, 2)?.min(NAMES_MAX);
    let strings = name_at + u64::from(be16(&header, 4)?);
    let list = read(name_at + 6, usize::from(count) * 12)?;
    let mut names = Vec::new();
    for r in list.chunks_exact(12) {
        let (platform, encoding, id) = (be16(r, 0)?, be16(r, 2)?, be16(r, 6)?);
        let (len, offset) = (be16(r, 8)?, be16(r, 10)?);
        if !FAMILY_IDS.contains(&id) || len == 0 || len > NAME_BYTES_MAX {
            continue;
        }
        let Some(bytes) = read(strings + u64::from(offset), usize::from(len)) else {
            continue;
        };
        let name = match (platform, encoding) {
            // Unicode and Windows: UTF-16, big-endian.
            (0 | 3, _) => {
                let units: Vec<u16> = bytes
                    .chunks_exact(2)
                    .map(|c| u16::from_be_bytes([c[0], c[1]]))
                    .collect();
                String::from_utf16(&units).ok()
            }
            // Macintosh Roman: its ASCII half only.
            (1, 0) if bytes.is_ascii() => String::from_utf8(bytes).ok(),
            _ => None,
        };
        if let Some(name) = name.map(|n| n.trim().to_owned())
            && !name.is_empty()
            && !name.chars().any(char::is_control)
            && !names.contains(&name)
        {
            names.push(name);
        }
    }
    Some(names)
}

fn be16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// A family a browser on `os` shows: the person's font files holding one are
/// the ones taken.
pub fn shown_on(os: FontSystem, family: &str) -> bool {
    fonts_of(os.os()).shown.iter().any(|f| f == family)
}

/// What the fonts taken for a system hold of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FontStatus {
    pub os: FontSystem,
    /// Taken: the system's font disk is made.
    pub taken: bool,
    /// The families a browser on the system shows that the fonts hold.
    pub families: usize,
    /// The families every machine of the system has (less the browser's own).
    pub base: usize,
    pub base_found: usize,
    /// Of those, the ones missing: the ones a page looks for to tell the
    /// system first, then the others, alphabetically.
    pub missing: Vec<String>,
}

impl FontStatus {
    /// For Windows or macOS, with the families the taken fonts hold (none
    /// before they are taken).
    pub fn of(os: FontSystem, taken: bool, families: &[String]) -> Self {
        let table = fonts_of(os.os());
        let has = |f: &String| families.contains(f);
        let base: Vec<&String> = table
            .essential
            .iter()
            .filter(|f| !table.carried.contains(f))
            .collect();
        let mut missing: Vec<String> = table.markers.iter().filter(|f| !has(f)).cloned().collect();
        missing.extend(
            base.iter()
                .filter(|f| !has(f) && !table.markers.contains(f))
                .map(|f| (*f).clone()),
        );
        Self {
            os,
            taken,
            families: families.iter().filter(|f| table.shown.contains(f)).count(),
            base: base.len(),
            base_found: base.iter().filter(|f| has(f)).count(),
            missing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A font with one `name` table naming `family` (Windows, UTF-16) and a
    /// style (ID 2, not a family).
    fn font(family: &str) -> Vec<u8> {
        let utf16: Vec<u8> = family.encode_utf16().flat_map(u16::to_be_bytes).collect();
        let style: Vec<u8> = "Regular".encode_utf16().flat_map(u16::to_be_bytes).collect();
        let mut name = Vec::new();
        name.extend([0, 0, 0, 2, 0, 30]);
        for (id, len, off) in [(1u16, utf16.len(), 0), (2, style.len(), utf16.len())] {
            for v in [
                3u16,
                1,
                0x409,
                id,
                u16::try_from(len).unwrap(),
                u16::try_from(off).unwrap(),
            ] {
                name.extend(v.to_be_bytes());
            }
        }
        name.extend(&utf16);
        name.extend(&style);
        let mut f = vec![0, 1, 0, 0, 0, 1, 0, 16, 0, 0, 0, 0];
        f.extend(b"name");
        f.extend([0; 4]);
        f.extend(28u32.to_be_bytes());
        f.extend(u32::try_from(name.len()).unwrap().to_be_bytes());
        f.extend(name);
        f
    }

    fn families(bytes: &[u8]) -> Option<Vec<String>> {
        font_families(&mut |at, len| {
            let at = usize::try_from(at).ok()?;
            bytes.get(at..at + len).map(<[u8]>::to_vec)
        })
    }

    #[test]
    fn a_font_and_a_collection_name_their_families() {
        assert_eq!(families(&font("Segoe UI")), Some(vec!["Segoe UI".to_owned()]));
        // A collection of two: its offsets point at each font's directory.
        let (a, b) = (font("Avenir"), font("Avenir Black"));
        let mut ttc = b"ttcf".to_vec();
        ttc.extend([0, 1, 0, 0, 0, 0, 0, 2]);
        let first = 20u32;
        let second = first + u32::try_from(a.len()).unwrap();
        ttc.extend(first.to_be_bytes());
        ttc.extend(second.to_be_bytes());
        // Each font's table offsets are from the file's start.
        for (f, at) in [(&a, first), (&b, second)] {
            let mut f = f.clone();
            f[20..24].copy_from_slice(&(at + 28).to_be_bytes());
            ttc.extend(f);
        }
        assert_eq!(
            families(&ttc),
            Some(vec!["Avenir".to_owned(), "Avenir Black".to_owned()])
        );
        assert_eq!(families(b"not a font at all"), None);
        assert_eq!(families(&font("Segoe UI")[..30]), None, "cut short");
    }

    #[test]
    fn the_status_says_what_of_the_base_is_missing_markers_first() {
        let none = FontStatus::of(FontSystem::Windows, false, &[]);
        assert_eq!(none.base_found, 0);
        assert_eq!(
            &none.missing[..4],
            ["Segoe UI", "Tahoma", "Cambria Math", "Nirmala UI"]
        );
        assert!(
            !none.missing.contains(&"Twemoji Mozilla".to_owned()),
            "the browser's own"
        );
        let some = FontStatus::of(
            FontSystem::Windows,
            true,
            &[
                "Segoe UI".to_owned(),
                "Tahoma".to_owned(),
                "Not A Windows Font".to_owned(),
            ],
        );
        assert_eq!((some.families, some.base_found), (2, 2));
        assert_eq!(some.missing[..2], ["Cambria Math", "Nirmala UI"]);
        assert!(
            shown_on(FontSystem::MacOs, "Helvetica Neue") && !shown_on(FontSystem::Windows, "Helvetica Neue")
        );
    }
}
