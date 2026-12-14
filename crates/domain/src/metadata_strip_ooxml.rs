//! Pure-Rust OOXML (`.docx`, `.xlsx`, `.pptx`) metadata scrubber.
//! Rewrites only `docProps/core.xml` and `docProps/app.xml` inside standard
//! non-ZIP64, non-encrypted ZIP archives; every other entry's compressed bytes
//! are copied verbatim. Complex or malformed archives return `None` (`Unchanged`).

use std::io::{Read, Write};

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;

use super::METADATA_STRIP_MAX_BYTES;
use super::xml::{TargetDocProp, XmlScrub, scrub_xml};
use super::zip::{
    CD_FIXED_BYTES, CD_SIG, EOCD_FIXED_BYTES, EOCD_SIG, LFH_FIXED_BYTES, LFH_SIG, RewrittenPayload, ZipEntry,
    parse_zip,
};

const METHOD_STORED: u16 = 0;
const METHOD_DEFLATE: u16 = 8;
const FLAG_DATA_DESCRIPTOR: u16 = 0x0008;

/// Upper bound on decompressed `docProps/*.xml` size (4 MiB).
const MAX_DOCPROP_XML_BYTES: usize = 4 * 1024 * 1024;
/// Neutral DOS timestamp (1980-01-01 00:00:00) written onto scrubbed property entries.
const DOS_EPOCH_TIME: u16 = 0x0000;
const DOS_EPOCH_DATE: u16 = 0x0021;

const CORE_PROPS_PATH: &str = "docProps/core.xml";
const APP_PROPS_PATH: &str = "docProps/app.xml";

enum DocPropScrub {
    Rewritten(RewrittenPayload),
    Clean,
    Invalid,
}

pub(super) fn strip_ooxml(archive: &[u8]) -> Option<Vec<u8>> {
    let mut entries = parse_zip(archive)?;
    let mut changed_any = false;
    let mut seen_core = false;
    let mut seen_app = false;
    for entry in &mut entries {
        if let Some(kind) = classify_entry(entry.name) {
            let slot = match kind {
                TargetDocProp::Core => &mut seen_core,
                TargetDocProp::App => &mut seen_app,
            };
            if std::mem::replace(slot, true) {
                return None;
            }
            match scrub_docprop_entry(entry, kind) {
                DocPropScrub::Rewritten(payload) => {
                    entry.replacement = Some(payload);
                    changed_any = true;
                }
                DocPropScrub::Clean => {}
                DocPropScrub::Invalid => return None,
            }
        }
    }
    changed_any.then(|| rebuild_zip(&entries))?
}

fn classify_entry(name: &[u8]) -> Option<TargetDocProp> {
    let text = std::str::from_utf8(name).ok()?;
    if text.eq_ignore_ascii_case(CORE_PROPS_PATH) {
        Some(TargetDocProp::Core)
    } else if text.eq_ignore_ascii_case(APP_PROPS_PATH) {
        Some(TargetDocProp::App)
    } else {
        None
    }
}

fn scrub_docprop_entry(entry: &ZipEntry<'_>, kind: TargetDocProp) -> DocPropScrub {
    let Ok(uncomp_len) = usize::try_from(entry.uncomp_size) else {
        return DocPropScrub::Invalid;
    };
    if uncomp_len > MAX_DOCPROP_XML_BYTES {
        return DocPropScrub::Invalid;
    }
    let Some(plain) = decompress_entry(entry, uncomp_len) else {
        return DocPropScrub::Invalid;
    };
    if crc32fast::hash(&plain) != entry.crc32 {
        return DocPropScrub::Invalid;
    }
    let Ok(xml) = std::str::from_utf8(&plain) else {
        return DocPropScrub::Invalid;
    };
    let scrubbed = match scrub_xml(xml, kind) {
        XmlScrub::Changed(s) => s,
        XmlScrub::Clean => return DocPropScrub::Clean,
        XmlScrub::Malformed => return DocPropScrub::Invalid,
    };
    encode_docprop(entry.method, scrubbed.as_bytes()).map_or(DocPropScrub::Invalid, DocPropScrub::Rewritten)
}

fn encode_docprop(method: u16, scrubbed_bytes: &[u8]) -> Option<RewrittenPayload> {
    let new_uncomp = u32::try_from(scrubbed_bytes.len()).ok()?;
    let new_crc = crc32fast::hash(scrubbed_bytes);
    let compressed = match method {
        METHOD_STORED => scrubbed_bytes.to_vec(),
        METHOD_DEFLATE => {
            let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
            enc.write_all(scrubbed_bytes).ok()?;
            enc.finish().ok()?
        }
        _ => return None,
    };
    u32::try_from(compressed.len()).ok()?;
    Some(RewrittenPayload {
        compressed,
        crc32: new_crc,
        uncomp_size: new_uncomp,
    })
}

fn decompress_entry(entry: &ZipEntry<'_>, expected_len: usize) -> Option<Vec<u8>> {
    match entry.method {
        METHOD_STORED => (entry.raw_data.len() == expected_len).then(|| entry.raw_data.to_vec()),
        METHOD_DEFLATE => {
            let cap = expected_len.min(MAX_DOCPROP_XML_BYTES);
            let limit = u64::try_from(cap).ok()? + 1;
            let mut dec = DeflateDecoder::new(entry.raw_data).take(limit);
            let mut buf = Vec::with_capacity(expected_len.min(64 * 1024));
            dec.read_to_end(&mut buf).ok()?;
            (buf.len() == expected_len).then_some(buf)
        }
        _ => None,
    }
}

fn push_common_fields(out: &mut Vec<u8>, e: &ZipEntry<'_>) -> Option<()> {
    let flags = e.flags & !FLAG_DATA_DESCRIPTOR;
    let (time, date, crc, comp, uncomp) = match &e.replacement {
        Some(rep) => (
            DOS_EPOCH_TIME,
            DOS_EPOCH_DATE,
            rep.crc32,
            u32::try_from(rep.compressed.len()).ok()?,
            rep.uncomp_size,
        ),
        None => (e.mod_time, e.mod_date, e.crc32, e.comp_size, e.uncomp_size),
    };
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&e.method.to_le_bytes());
    out.extend_from_slice(&time.to_le_bytes());
    out.extend_from_slice(&date.to_le_bytes());
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&comp.to_le_bytes());
    out.extend_from_slice(&uncomp.to_le_bytes());
    Some(())
}

fn rebuilt_size(entries: &[ZipEntry<'_>]) -> Option<usize> {
    let mut total = EOCD_FIXED_BYTES;
    for e in entries {
        let (lfh_extra, data_len, cd_extra, comment) = match &e.replacement {
            Some(rep) => (0, rep.compressed.len(), 0, 0),
            None => (
                e.lfh_extra.len(),
                e.raw_data.len(),
                e.cd_extra.len(),
                e.comment.len(),
            ),
        };
        let entry_len = LFH_FIXED_BYTES
            .checked_add(CD_FIXED_BYTES)?
            .checked_add(e.name.len().checked_mul(2)?)?
            .checked_add(lfh_extra)?
            .checked_add(data_len)?
            .checked_add(cd_extra)?
            .checked_add(comment)?;
        total = total.checked_add(entry_len)?;
        if total > METADATA_STRIP_MAX_BYTES {
            return None;
        }
    }
    Some(total)
}

fn rebuild_zip(entries: &[ZipEntry<'_>]) -> Option<Vec<u8>> {
    let total = rebuilt_size(entries)?;
    let mut out = Vec::with_capacity(total);
    let mut local_offsets = Vec::with_capacity(entries.len());

    for e in entries {
        local_offsets.push(u32::try_from(out.len()).ok()?);
        let (lfh_extra, data) = match &e.replacement {
            Some(rep) => (&[][..], rep.compressed.as_slice()),
            None => (e.lfh_extra, e.raw_data),
        };
        out.extend_from_slice(&LFH_SIG.to_le_bytes());
        out.extend_from_slice(&e.lfh_version.to_le_bytes());
        push_common_fields(&mut out, e)?;
        out.extend_from_slice(&u16::try_from(e.name.len()).ok()?.to_le_bytes());
        out.extend_from_slice(&u16::try_from(lfh_extra.len()).ok()?.to_le_bytes());
        out.extend_from_slice(e.name);
        out.extend_from_slice(lfh_extra);
        out.extend_from_slice(data);
    }

    let cd_offset = u32::try_from(out.len()).ok()?;
    for (e, &local_offset) in entries.iter().zip(&local_offsets) {
        let (cd_extra, comment) = match &e.replacement {
            Some(_) => (&[][..], &[][..]),
            None => (e.cd_extra, e.comment),
        };
        out.extend_from_slice(&CD_SIG.to_le_bytes());
        out.extend_from_slice(&e.version_made_by.to_le_bytes());
        out.extend_from_slice(&e.version_needed.to_le_bytes());
        push_common_fields(&mut out, e)?;
        out.extend_from_slice(&u16::try_from(e.name.len()).ok()?.to_le_bytes());
        out.extend_from_slice(&u16::try_from(cd_extra.len()).ok()?.to_le_bytes());
        out.extend_from_slice(&u16::try_from(comment.len()).ok()?.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&e.int_attrs.to_le_bytes());
        out.extend_from_slice(&e.ext_attrs.to_le_bytes());
        out.extend_from_slice(&local_offset.to_le_bytes());
        out.extend_from_slice(e.name);
        out.extend_from_slice(cd_extra);
        out.extend_from_slice(comment);
    }

    let cd_size = u32::try_from(out.len()).ok()?.checked_sub(cd_offset)?;
    let count = u16::try_from(entries.len()).ok()?;
    out.extend_from_slice(&EOCD_SIG.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    Some(out)
}

#[cfg(test)]
#[path = "metadata_strip_ooxml_tests.rs"]
mod tests;
