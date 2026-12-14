//! Pure-Rust, zero-`unsafe` metadata scrubber for files uploaded from this
//! computer into a machine. Strips identity-bearing fields from JPEG, PNG, and
//! OOXML Office documents (`.docx`, `.xlsx`, `.pptx`) without modifying the
//! original file on disk; unsupported, oversized, or malformed inputs pass
//! through untouched so a file is never corrupted.

#[path = "metadata_strip_ooxml.rs"]
mod ooxml;
#[path = "metadata_strip_xml.rs"]
mod xml;
#[path = "metadata_strip_zip.rs"]
mod zip;

/// Maximum file size scrubbed in memory (64 MiB). Larger files pass through untouched.
pub const METADATA_STRIP_MAX_BYTES: usize = 64 * 1024 * 1024;

const JPEG_MARKER_PREFIX: u8 = 0xFF;
const JPEG_STUFFED_ZERO: u8 = 0x00;
const JPEG_TEM: u8 = 0x01;
const JPEG_RST_FIRST: u8 = 0xD0;
const JPEG_RST_LAST: u8 = 0xD7;
const JPEG_SOI: u8 = 0xD8;
const JPEG_EOI: u8 = 0xD9;
const JPEG_SOS: u8 = 0xDA;
const JPEG_APP1: u8 = 0xE1;
const JPEG_APP2: u8 = 0xE2;
const JPEG_APP12: u8 = 0xEC;
const JPEG_APP13: u8 = 0xED;
const JPEG_COM: u8 = 0xFE;
const JPEG_SEGMENT_LEN_BYTES: usize = 2;
const JPEG_ICC_PREFIX: &[u8] = b"ICC_PROFILE\0";

const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
const PNG_CHUNK_HEADER_BYTES: usize = 8;
const PNG_CRC_BYTES: usize = 4;
const PNG_IHDR: [u8; 4] = *b"IHDR";
const PNG_IDAT: [u8; 4] = *b"IDAT";
const PNG_IEND: [u8; 4] = *b"IEND";
const PNG_STRIPPED_CHUNKS: [[u8; 4]; 5] = [*b"tEXt", *b"zTXt", *b"iTXt", *b"eXIf", *b"tIME"];

/// Format family whose metadata was removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StripKind {
    Jpeg,
    Png,
    OfficeXml,
}

/// Result of attempting to strip metadata from a file's bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StripOutcome {
    /// Unsupported format, over the size cap, malformed, or already clean.
    Unchanged,
    /// Metadata was removed; `bytes` holds the scrubbed copy.
    Stripped { bytes: Vec<u8>, removed: StripKind },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Jpeg,
    Png,
    OfficeXml,
}

fn detect_format(filename: &str) -> Option<Format> {
    let ext = filename.rsplit_once('.')?.1;
    if ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg") {
        Some(Format::Jpeg)
    } else if ext.eq_ignore_ascii_case("png") {
        Some(Format::Png)
    } else if ext.eq_ignore_ascii_case("docx")
        || ext.eq_ignore_ascii_case("xlsx")
        || ext.eq_ignore_ascii_case("pptx")
    {
        Some(Format::OfficeXml)
    } else {
        None
    }
}

/// Whether `filename` has an extension inspected by [`strip_file_metadata`].
#[must_use]
pub fn supports_metadata_strip(filename: &str) -> bool {
    detect_format(filename).is_some()
}

/// Strips identity metadata from supported formats (JPEG, PNG, OOXML).
/// Returns [`StripOutcome::Unchanged`] if the format is unsupported, exceeds
/// [`METADATA_STRIP_MAX_BYTES`], carries no metadata to remove, or is malformed.
#[must_use]
pub fn strip_file_metadata(filename: &str, bytes: &[u8]) -> StripOutcome {
    if bytes.len() > METADATA_STRIP_MAX_BYTES {
        return StripOutcome::Unchanged;
    }
    let Some(format) = detect_format(filename) else {
        return StripOutcome::Unchanged;
    };
    match format {
        Format::Jpeg => strip_jpeg(bytes).map_or(StripOutcome::Unchanged, |bytes| StripOutcome::Stripped {
            bytes,
            removed: StripKind::Jpeg,
        }),
        Format::Png => strip_png(bytes).map_or(StripOutcome::Unchanged, |bytes| StripOutcome::Stripped {
            bytes,
            removed: StripKind::Png,
        }),
        Format::OfficeXml => {
            ooxml::strip_ooxml(bytes).map_or(StripOutcome::Unchanged, |bytes| StripOutcome::Stripped {
                bytes,
                removed: StripKind::OfficeXml,
            })
        }
    }
}

fn should_strip_jpeg_segment(marker: u8, payload: &[u8]) -> bool {
    match marker {
        JPEG_APP1 | JPEG_APP12 | JPEG_APP13 | JPEG_COM => true,
        // Preserve embedded ICC color profiles so image colors do not shift;
        // drop other APP2 payloads (such as MPF embedded thumbnails).
        JPEG_APP2 => !payload.starts_with(JPEG_ICC_PREFIX),
        _ => false,
    }
}

fn strip_jpeg(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() < 4 || bytes[0] != JPEG_MARKER_PREFIX || bytes[1] != JPEG_SOI {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len());
    out.extend_from_slice(&[JPEG_MARKER_PREFIX, JPEG_SOI]);
    let mut pos = 2usize;
    let mut saw_sos = false;
    let mut saw_eoi = false;
    let mut removed_any = false;

    while pos < bytes.len() {
        if *bytes.get(pos)? != JPEG_MARKER_PREFIX {
            return None;
        }
        while bytes.get(pos) == Some(&JPEG_MARKER_PREFIX) {
            pos += 1;
        }
        let marker = *bytes.get(pos)?;
        pos += 1;
        if marker == JPEG_STUFFED_ZERO || marker == JPEG_SOI {
            return None;
        }
        if marker == JPEG_EOI {
            out.extend_from_slice(&[JPEG_MARKER_PREFIX, JPEG_EOI]);
            if pos < bytes.len() {
                // Drop trailing bytes after EOI (such as MPF secondary JPEGs or
                // Motion Photo containers that carry embedded EXIF/GPS/timestamps).
                removed_any = true;
            }
            saw_eoi = true;
            break;
        }
        if marker == JPEG_TEM || (JPEG_RST_FIRST..=JPEG_RST_LAST).contains(&marker) {
            out.extend_from_slice(&[JPEG_MARKER_PREFIX, marker]);
            continue;
        }
        let len_bytes: [u8; 2] = bytes.get(pos..pos + JPEG_SEGMENT_LEN_BYTES)?.try_into().ok()?;
        let seg_len = usize::from(u16::from_be_bytes(len_bytes));
        if seg_len < JPEG_SEGMENT_LEN_BYTES {
            return None;
        }
        let seg_end = pos.checked_add(seg_len)?;
        let segment = bytes.get(pos..seg_end)?;
        let payload = &segment[JPEG_SEGMENT_LEN_BYTES..];
        pos = seg_end;

        if marker == JPEG_SOS {
            saw_sos = true;
            out.extend_from_slice(&[JPEG_MARKER_PREFIX, marker]);
            out.extend_from_slice(segment);
            let scan_end = find_jpeg_scan_end(bytes, pos)?;
            out.extend_from_slice(&bytes[pos..scan_end]);
            pos = scan_end;
        } else if should_strip_jpeg_segment(marker, payload) {
            removed_any = true;
        } else {
            out.extend_from_slice(&[JPEG_MARKER_PREFIX, marker]);
            out.extend_from_slice(segment);
        }
    }

    (saw_sos && saw_eoi && removed_any).then_some(out)
}

/// Scans entropy-coded JPEG data starting at `start` and returns the index of
/// the `0xFF` byte opening the next non-restart marker (such as EOI or another scan).
fn find_jpeg_scan_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut i = start;
    while i < bytes.len() {
        if bytes[i] != JPEG_MARKER_PREFIX {
            i += 1;
            continue;
        }
        let marker_start = i;
        let mut j = i + 1;
        while bytes.get(j) == Some(&JPEG_MARKER_PREFIX) {
            j += 1;
        }
        let next = *bytes.get(j)?;
        if next == JPEG_STUFFED_ZERO {
            if j != i + 1 {
                return None;
            }
            i = j + 1;
        } else if (JPEG_RST_FIRST..=JPEG_RST_LAST).contains(&next) {
            i = j + 1;
        } else {
            return Some(marker_start);
        }
    }
    None
}

fn strip_png(bytes: &[u8]) -> Option<Vec<u8>> {
    if !bytes.starts_with(&PNG_SIGNATURE) {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len());
    out.extend_from_slice(&PNG_SIGNATURE);
    let mut pos = PNG_SIGNATURE.len();
    let mut first = true;
    let mut saw_idat = false;
    let mut saw_iend = false;
    let mut removed_any = false;

    while pos < bytes.len() {
        let header_end = pos.checked_add(PNG_CHUNK_HEADER_BYTES)?;
        let header = bytes.get(pos..header_end)?;
        let len_bytes: [u8; 4] = header[0..4].try_into().ok()?;
        let chunk_type: [u8; 4] = header[4..8].try_into().ok()?;
        let data_len = usize::try_from(u32::from_be_bytes(len_bytes)).ok()?;
        let data_end = header_end.checked_add(data_len)?;
        let chunk_end = data_end.checked_add(PNG_CRC_BYTES)?;
        let data = bytes.get(header_end..data_end)?;
        let crc_bytes: [u8; 4] = bytes.get(data_end..chunk_end)?.try_into().ok()?;
        let expected_crc = u32::from_be_bytes(crc_bytes);

        let mut hasher = crc32fast::Hasher::new();
        hasher.update(&chunk_type);
        hasher.update(data);
        if hasher.finalize() != expected_crc {
            return None;
        }

        if first {
            if chunk_type != PNG_IHDR {
                return None;
            }
            first = false;
        }
        if chunk_type == PNG_IDAT {
            saw_idat = true;
        }

        if PNG_STRIPPED_CHUNKS.contains(&chunk_type) {
            removed_any = true;
        } else {
            out.extend_from_slice(&bytes[pos..chunk_end]);
        }

        pos = chunk_end;
        if chunk_type == PNG_IEND {
            if data_len != 0 || pos != bytes.len() {
                return None;
            }
            saw_iend = true;
            break;
        }
    }

    (saw_idat && saw_iend && removed_any).then_some(out)
}

#[cfg(test)]
#[path = "metadata_strip_tests.rs"]
mod tests;
