use std::io::{Read, Write};

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;

use super::super::xml::{TargetDocProp, XmlScrub, scrub_xml};
use super::super::{StripKind, StripOutcome, strip_file_metadata};

struct ZipSpec<'a> {
    name: &'a str,
    data: &'a [u8],
    deflate: bool,
    flags: u16,
}

fn build_zip(specs: &[ZipSpec<'_>]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut cd = Vec::new();
    for spec in specs {
        let off = u32::try_from(out.len()).unwrap();
        let crc = crc32fast::hash(spec.data);
        let method: u16 = if spec.deflate { 8 } else { 0 };
        let comp = if spec.deflate {
            let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
            enc.write_all(spec.data).unwrap();
            enc.finish().unwrap()
        } else {
            spec.data.to_vec()
        };
        let comp_len = u32::try_from(comp.len()).unwrap();
        let uncomp_len = u32::try_from(spec.data.len()).unwrap();
        let name = spec.name.as_bytes();
        let name_len = u16::try_from(name.len()).unwrap();
        let has_dd = spec.flags & 0x0008 != 0;

        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&spec.flags.to_le_bytes());
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0x0021u16.to_le_bytes());
        out.extend_from_slice(&(if has_dd { 0 } else { crc }).to_le_bytes());
        out.extend_from_slice(&(if has_dd { 0 } else { comp_len }).to_le_bytes());
        out.extend_from_slice(&(if has_dd { 0 } else { uncomp_len }).to_le_bytes());
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name);
        out.extend_from_slice(&comp);
        if has_dd {
            out.extend_from_slice(&0x0807_4b50u32.to_le_bytes());
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&comp_len.to_le_bytes());
            out.extend_from_slice(&uncomp_len.to_le_bytes());
        }

        cd.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        cd.extend_from_slice(&20u16.to_le_bytes());
        cd.extend_from_slice(&20u16.to_le_bytes());
        cd.extend_from_slice(&spec.flags.to_le_bytes());
        cd.extend_from_slice(&method.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0x0021u16.to_le_bytes());
        cd.extend_from_slice(&crc.to_le_bytes());
        cd.extend_from_slice(&comp_len.to_le_bytes());
        cd.extend_from_slice(&uncomp_len.to_le_bytes());
        cd.extend_from_slice(&name_len.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u32.to_le_bytes());
        cd.extend_from_slice(&off.to_le_bytes());
        cd.extend_from_slice(name);
    }
    let cd_off = u32::try_from(out.len()).unwrap();
    let cd_size = u32::try_from(cd.len()).unwrap();
    let count = u16::try_from(specs.len()).unwrap();
    out.extend_from_slice(&cd);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_off.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

fn read_zip_entries(archive: &[u8]) -> Vec<(String, Vec<u8>)> {
    let eocd = archive.len() - 22;
    assert_eq!(&archive[eocd..eocd + 4], &0x0605_4b50u32.to_le_bytes());
    let count = u16::from_le_bytes(archive[eocd + 10..eocd + 12].try_into().unwrap()) as usize;
    let cd_off = u32::from_le_bytes(archive[eocd + 16..eocd + 20].try_into().unwrap()) as usize;
    let mut at = cd_off;
    let mut out = Vec::new();
    for _ in 0..count {
        assert_eq!(&archive[at..at + 4], &0x0201_4b50u32.to_le_bytes());
        let flags = u16::from_le_bytes(archive[at + 8..at + 10].try_into().unwrap());
        assert_eq!(flags & 0x0008, 0, "data descriptor flag cleared on rewrite");
        let method = u16::from_le_bytes(archive[at + 10..at + 12].try_into().unwrap());
        let crc = u32::from_le_bytes(archive[at + 16..at + 20].try_into().unwrap());
        let comp = u32::from_le_bytes(archive[at + 20..at + 24].try_into().unwrap()) as usize;
        let uncomp = u32::from_le_bytes(archive[at + 24..at + 28].try_into().unwrap()) as usize;
        let nlen = u16::from_le_bytes(archive[at + 28..at + 30].try_into().unwrap()) as usize;
        let elen = u16::from_le_bytes(archive[at + 30..at + 32].try_into().unwrap()) as usize;
        let clen = u16::from_le_bytes(archive[at + 32..at + 34].try_into().unwrap()) as usize;
        let loff = u32::from_le_bytes(archive[at + 42..at + 46].try_into().unwrap()) as usize;
        let name = std::str::from_utf8(&archive[at + 46..at + 46 + nlen])
            .unwrap()
            .to_owned();
        at += 46 + nlen + elen + clen;

        assert_eq!(&archive[loff..loff + 4], &0x0403_4b50u32.to_le_bytes());
        let local_name_len = u16::from_le_bytes(archive[loff + 26..loff + 28].try_into().unwrap()) as usize;
        let local_extra_len = u16::from_le_bytes(archive[loff + 28..loff + 30].try_into().unwrap()) as usize;
        let data_start = loff + 30 + local_name_len + local_extra_len;
        let raw = &archive[data_start..data_start + comp];
        assert!(method == 0 || method == 8, "unexpected method {method}");
        let plain = if method == 0 {
            raw.to_vec()
        } else {
            let mut dec = DeflateDecoder::new(raw);
            let mut buf = Vec::new();
            dec.read_to_end(&mut buf).unwrap();
            buf
        };
        assert_eq!(plain.len(), uncomp);
        assert_eq!(crc32fast::hash(&plain), crc);
        out.push((name, plain));
    }
    out
}

fn expect_ooxml_stripped(filename: &str, input: &[u8]) -> Vec<u8> {
    crate::fixtures_out::save(&format!("strip-{}-{filename}", input.len()), input);
    let outcome = strip_file_metadata(filename, input);
    let stripped = match outcome {
        StripOutcome::Stripped { bytes, removed } => {
            assert_eq!(removed, StripKind::OfficeXml);
            Some(bytes)
        }
        StripOutcome::Unchanged => None,
    };
    stripped.expect("expected OOXML metadata to be stripped")
}

#[test]
fn ooxml_scrubs_author_and_company_and_roundtrips_valid_zip() {
    let doc_xml = b"<w:document><w:body><w:p>Hello world</w:p></w:body></w:document>";
    let core_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<cp:coreProperties xmlns:cp="urn:cp" xmlns:dc="urn:dc" xmlns:dcterms="urn:dt" xmlns:xsi="urn:xsi">"#,
        r#"<dc:title>Quarterly Report</dc:title>"#,
        r#"<dc:creator>Jane Realname</dc:creator>"#,
        r#"<cp:lastModifiedBy>Bob Realname</cp:lastModifiedBy>"#,
        r#"<dcterms:created xsi:type="dcterms:W3CDTF">2026-01-15T10:20:30Z</dcterms:created>"#,
        r#"<dcterms:modified xsi:type="dcterms:W3CDTF">2026-01-16T11:22:33Z</dcterms:modified>"#,
        r#"</cp:coreProperties>"#,
    );
    let app_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Properties xmlns="urn:app">"#,
        r#"<Application>Microsoft Office Word</Application>"#,
        r#"<Company>Secret Corp LLC</Company>"#,
        r#"<Manager>Chief Boss</Manager>"#,
        r#"</Properties>"#,
    );

    let docx = build_zip(&[
        ZipSpec {
            name: "word/document.xml",
            data: doc_xml,
            deflate: true,
            flags: 0x0008,
        },
        ZipSpec {
            name: "docProps/core.xml",
            data: core_xml.as_bytes(),
            deflate: true,
            flags: 0,
        },
        ZipSpec {
            name: "docProps/app.xml",
            data: app_xml.as_bytes(),
            deflate: false,
            flags: 0,
        },
    ]);

    for filename in ["report.docx", "sheet.XLSX", "deck.pptx"] {
        let bytes = expect_ooxml_stripped(filename, &docx);
        let entries = read_zip_entries(&bytes);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0], ("word/document.xml".into(), doc_xml.to_vec()));

        let core_out = std::str::from_utf8(&entries[1].1).unwrap();
        assert!(core_out.contains("<dc:title>Quarterly Report</dc:title>"));
        assert!(core_out.contains("<dc:creator></dc:creator>"));
        assert!(core_out.contains("<cp:lastModifiedBy></cp:lastModifiedBy>"));
        for secret in ["Jane Realname", "Bob Realname", "2026-01-15", "2026-01-16"] {
            assert!(!core_out.contains(secret), "removed {secret}");
        }

        let app_out = std::str::from_utf8(&entries[2].1).unwrap();
        assert!(app_out.contains("<Application>Microsoft Office Word</Application>"));
        assert!(app_out.contains("<Company></Company>"));
        assert!(app_out.contains("<Manager></Manager>"));
        for secret in ["Secret Corp LLC", "Chief Boss"] {
            assert!(!app_out.contains(secret), "removed {secret}");
        }

        assert_eq!(strip_file_metadata(filename, &bytes), StripOutcome::Unchanged);
    }
}

#[test]
fn overlapping_cd_offsets_are_rejected_to_prevent_amplification() {
    let mut zip = build_zip(&[
        ZipSpec {
            name: "docProps/core.xml",
            data: b"<cp:coreProperties><dc:creator>Alice</dc:creator></cp:coreProperties>",
            deflate: false,
            flags: 0,
        },
        ZipSpec {
            name: "word/media.bin",
            data: b"0123456789abcdef",
            deflate: false,
            flags: 0,
        },
        ZipSpec {
            name: "word/media.bin",
            data: b"0123456789abcdef",
            deflate: false,
            flags: 0,
        },
    ]);
    // Point the third CD entry's local_offset to the second entry's offset (same
    // LFH filename, so it reaches and triggers the overlapping-span guard).
    let eocd = zip.len() - 22;
    let cd_off = u32::from_le_bytes(zip[eocd + 16..eocd + 20].try_into().unwrap()) as usize;
    let first_nlen = u16::from_le_bytes(zip[cd_off + 28..cd_off + 30].try_into().unwrap()) as usize;
    let second_cd = cd_off + 46 + first_nlen;
    let second_nlen = u16::from_le_bytes(zip[second_cd + 28..second_cd + 30].try_into().unwrap()) as usize;
    let third_cd = second_cd + 46 + second_nlen;
    let second_off: [u8; 4] = zip[second_cd + 42..second_cd + 46].try_into().unwrap();
    zip[third_cd + 42..third_cd + 46].copy_from_slice(&second_off);

    assert_eq!(strip_file_metadata("bomb.docx", &zip), StripOutcome::Unchanged);
}

#[test]
fn duplicate_docprops_encrypted_lfh_and_name_mismatch_return_unchanged() {
    let core = b"<cp:coreProperties><dc:creator>Alice</dc:creator></cp:coreProperties>";
    let dup_core = build_zip(&[
        ZipSpec {
            name: "docProps/core.xml",
            data: core,
            deflate: false,
            flags: 0,
        },
        ZipSpec {
            name: "docProps/CORE.XML",
            data: core,
            deflate: false,
            flags: 0,
        },
    ]);
    assert_eq!(
        strip_file_metadata("dup.docx", &dup_core),
        StripOutcome::Unchanged
    );

    // Encrypted entry (either CD or LFH flag bits 0x0001 / 0x0040 / 0x2000).
    for flag in [0x0001u16, 0x0040, 0x2000] {
        let enc = build_zip(&[ZipSpec {
            name: "docProps/core.xml",
            data: core,
            deflate: false,
            flags: flag,
        }]);
        assert_eq!(strip_file_metadata("locked.docx", &enc), StripOutcome::Unchanged);
    }

    // LFH filename disagrees with CD filename.
    let mut mismatch = build_zip(&[ZipSpec {
        name: "docProps/core.xml",
        data: core,
        deflate: false,
        flags: 0,
    }]);
    mismatch[30] = b'X';
    assert_eq!(
        strip_file_metadata("badname.docx", &mismatch),
        StripOutcome::Unchanged
    );
}

#[test]
fn overlapping_xml_comment_and_pi_tokens_are_treated_as_malformed() {
    assert!(matches!(
        scrub_xml("<!--><dc:creator>Alice</dc:creator>", TargetDocProp::Core),
        XmlScrub::Malformed
    ));
    assert!(matches!(
        scrub_xml("<?><dc:creator>Alice</dc:creator>", TargetDocProp::Core),
        XmlScrub::Malformed
    ));
    assert!(matches!(
        scrub_xml("<!----><dc:creator>Alice</dc:creator>", TargetDocProp::Core),
        XmlScrub::Changed(_)
    ));
}

#[test]
fn last_printed_is_removed_and_cdata_or_comments_inside_scrubbed_elements_are_tolerated() {
    let core_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<cp:coreProperties xmlns:cp="urn:cp" xmlns:dc="urn:dc">"#,
        r#"<dc:creator><![CDATA[Jane <Realname>]]></dc:creator>"#,
        r#"<cp:lastModifiedBy><!-- editor -->Bob<!-- trailing --></cp:lastModifiedBy>"#,
        r#"<cp:lastPrinted><!-- printed -->2026-02-01T09:30:00Z</cp:lastPrinted>"#,
        r#"</cp:coreProperties>"#,
    );
    let out = match scrub_xml(core_xml, TargetDocProp::Core) {
        XmlScrub::Changed(out) => Some(out),
        XmlScrub::Clean | XmlScrub::Malformed => None,
    }
    .expect("expected core.xml to be scrubbed cleanly");
    assert!(out.contains("<dc:creator></dc:creator>"), "{out}");
    assert!(out.contains("<cp:lastModifiedBy></cp:lastModifiedBy>"), "{out}");
    for secret in ["Jane", "Realname", "Bob", "lastPrinted", "2026-02-01", "editor"] {
        assert!(!out.contains(secret), "removed {secret} in {out}");
    }

    // Unclosed CDATA or nested elements inside a scrubbed tag remain Malformed.
    assert!(matches!(
        scrub_xml("<dc:creator><![CDATA[unclosed</dc:creator>", TargetDocProp::Core),
        XmlScrub::Malformed
    ));
    assert!(matches!(
        scrub_xml(
            "<dc:creator><nested>Alice</nested></dc:creator>",
            TargetDocProp::Core
        ),
        XmlScrub::Malformed
    ));
}
