use super::*;

fn jpeg_segment(marker: u8, payload: &[u8]) -> Vec<u8> {
    let len = u16::try_from(payload.len() + 2).unwrap();
    let mut out = vec![0xFF, marker];
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(payload);
    out
}

fn png_chunk(kind: [u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&u32::try_from(data.len()).unwrap().to_be_bytes());
    out.extend_from_slice(&kind);
    out.extend_from_slice(data);
    let mut h = crc32fast::Hasher::new();
    h.update(&kind);
    h.update(data);
    out.extend_from_slice(&h.finalize().to_be_bytes());
    out
}

fn parse_png_chunk_types(bytes: &[u8]) -> Vec<[u8; 4]> {
    assert!(bytes.starts_with(&PNG_SIGNATURE));
    let mut pos = PNG_SIGNATURE.len();
    let mut kinds = Vec::new();
    while pos < bytes.len() {
        let len = u32::from_be_bytes(bytes[pos..pos + 4].try_into().unwrap()) as usize;
        let kind: [u8; 4] = bytes[pos + 4..pos + 8].try_into().unwrap();
        let data = &bytes[pos + 8..pos + 8 + len];
        let crc = u32::from_be_bytes(bytes[pos + 8 + len..pos + 12 + len].try_into().unwrap());
        let mut h = crc32fast::Hasher::new();
        h.update(&kind);
        h.update(data);
        assert_eq!(h.finalize(), crc, "valid CRC for {kind:?}");
        kinds.push(kind);
        pos += 12 + len;
    }
    kinds
}

fn expect_stripped(filename: &str, input: &[u8], expected: StripKind) -> Vec<u8> {
    crate::fixtures_out::save(&format!("strip-{}-{filename}", input.len()), input);
    let outcome = strip_file_metadata(filename, input);
    let stripped = match outcome {
        StripOutcome::Stripped { bytes, removed } => {
            assert_eq!(removed, expected);
            Some(bytes)
        }
        StripOutcome::Unchanged => None,
    };
    stripped.expect("expected metadata to be stripped")
}

#[test]
fn jpeg_strips_exif_xmp_iptc_com_and_preserves_icc_and_scan_data() {
    let app0 = jpeg_segment(0xE0, b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
    let exif = jpeg_segment(0xE1, b"Exif\0\0GPS-37.7749-iPhone16Pro");
    let xmp = jpeg_segment(0xE1, b"http://ns.adobe.com/xap/1.0/\0<x:xmpmeta/>");
    let icc = jpeg_segment(0xE2, b"ICC_PROFILE\0\x01\x01srgb-profile-bytes");
    let mpf = jpeg_segment(0xE2, b"MPF\0thumbnail-metadata");
    let iptc = jpeg_segment(0xED, b"Photoshop 3.0\0Author:Alice");
    let com = jpeg_segment(0xFE, b"Secret camera note");
    let dqt = jpeg_segment(0xDB, &[0, 16, 11, 10]);
    let sof = jpeg_segment(0xC0, &[8, 0, 1, 0, 1, 1, 1, 0x11, 0]);
    let dht = jpeg_segment(0xC4, &[0, 1, 0]);
    let sos = jpeg_segment(0xDA, &[1, 1, 0, 0, 63, 0]);
    let scan = [0x12, 0xFF, 0x00, 0x34, 0xFF, 0xD0, 0x56, 0x78];

    let mut jpg = vec![0xFF, 0xD8];
    for part in [
        &app0, &exif, &xmp, &icc, &mpf, &iptc, &com, &dqt, &sof, &dht, &sos,
    ] {
        jpg.extend_from_slice(part);
    }
    jpg.extend_from_slice(&scan);
    jpg.extend_from_slice(&[0xFF, 0xD9]);

    let bytes = expect_stripped("photo.JPG", &jpg, StripKind::Jpeg);
    for secret in [
        b"GPS-37.7749".as_slice(),
        b"iPhone16Pro",
        b"xmpmeta",
        b"Author:Alice",
        b"Secret camera",
        b"MPF\0",
    ] {
        assert!(
            !bytes.windows(secret.len()).any(|w| w == secret),
            "removed {secret:?}"
        );
    }
    for kept in [&app0, &icc, &dqt, &sof, &dht, &sos] {
        assert!(
            bytes.windows(kept.len()).any(|w| w == kept.as_slice()),
            "kept segment"
        );
    }
    assert!(
        bytes.windows(scan.len()).any(|w| w == scan),
        "scan data bit-for-bit"
    );
    assert!(bytes.ends_with(&[0xFF, 0xD9]), "EOI preserved");
    assert_eq!(strip_file_metadata("photo.jpg", &bytes), StripOutcome::Unchanged);
}

#[test]
fn jpeg_drops_trailing_mpf_or_motion_photo_bytes_after_eoi() {
    let mut clean_jpg = vec![0xFF, 0xD8];
    clean_jpg.extend_from_slice(&jpeg_segment(0xDA, &[1, 1, 0, 0, 63, 0]));
    clean_jpg.extend_from_slice(&[0x12, 0x34]);
    clean_jpg.extend_from_slice(&[0xFF, 0xD9]);

    let mut with_trailer = clean_jpg.clone();
    // Appended Motion Photo MP4 / secondary MPF JPEG carrying GPS & timestamps.
    with_trailer.extend_from_slice(b"\x00\x00\x00\x18ftypmp42GPS+37.7749-122.4194");

    let bytes = expect_stripped("motion.jpg", &with_trailer, StripKind::Jpeg);
    assert_eq!(bytes, clean_jpg, "trailing bytes after EOI dropped cleanly");
    assert_eq!(strip_file_metadata("motion.jpg", &bytes), StripOutcome::Unchanged);
}

#[test]
fn jpeg_progressive_scans_and_malformed_fallbacks_work() {
    let mut prog = vec![0xFF, 0xD8];
    prog.extend_from_slice(&jpeg_segment(0xE1, b"Exif\0\0secret"));
    prog.extend_from_slice(&jpeg_segment(0xDA, &[1, 1, 0, 0, 0, 0]));
    prog.extend_from_slice(&[0xAA, 0xFF, 0x00, 0xBB]);
    prog.extend_from_slice(&jpeg_segment(0xC4, &[0, 1]));
    prog.extend_from_slice(&jpeg_segment(0xDA, &[1, 1, 0, 1, 63, 0]));
    prog.extend_from_slice(&[0xCC, 0xDD]);
    prog.extend_from_slice(&[0xFF, 0xD9]);

    let bytes = expect_stripped("p.jpeg", &prog, StripKind::Jpeg);
    assert!(bytes.windows(4).any(|w| w == [0xAA, 0xFF, 0x00, 0xBB]));
    assert!(bytes.windows(2).any(|w| w == [0xCC, 0xDD]));

    // Truncated (no EOI), invalid length (<2), or wrong magic all pass through untouched.
    let truncated = &prog[..prog.len() - 2];
    assert_eq!(strip_file_metadata("t.jpg", truncated), StripOutcome::Unchanged);
    assert_eq!(
        strip_file_metadata("bad.jpg", &[0xFF, 0xD8, 0xFF, 0xE1, 0x00, 0x01]),
        StripOutcome::Unchanged
    );
    assert_eq!(
        strip_file_metadata("fake.jpg", b"not a jpeg"),
        StripOutcome::Unchanged
    );
}

#[test]
fn png_strips_metadata_chunks_and_preserves_image_and_color_chunks() {
    let mut png = PNG_SIGNATURE.to_vec();
    png.extend_from_slice(&png_chunk(*b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0]));
    png.extend_from_slice(&png_chunk(*b"sRGB", &[0]));
    png.extend_from_slice(&png_chunk(*b"iCCP", b"Display P3\0\0xyz"));
    png.extend_from_slice(&png_chunk(*b"pHYs", &[0, 0, 11, 19, 0, 0, 11, 19, 1]));
    png.extend_from_slice(&png_chunk(*b"tEXt", b"Software\0macOS Screenshot"));
    png.extend_from_slice(&png_chunk(*b"zTXt", b"Comment\0\0compressed"));
    png.extend_from_slice(&png_chunk(*b"iTXt", b"XML:com.adobe.xmp\0\0\0\0\0<x/>"));
    png.extend_from_slice(&png_chunk(*b"eXIf", b"MM\0*gps-coords"));
    png.extend_from_slice(&png_chunk(*b"tIME", &[7, 234, 12, 12, 10, 20, 30]));
    png.extend_from_slice(&png_chunk(
        *b"IDAT",
        &[0x78, 0x9C, 0x63, 0x00, 0x00, 0x00, 0x02, 0x00, 0x01],
    ));
    png.extend_from_slice(&png_chunk(*b"IEND", &[]));

    let bytes = expect_stripped("shot.png", &png, StripKind::Png);
    assert_eq!(
        parse_png_chunk_types(&bytes),
        vec![*b"IHDR", *b"sRGB", *b"iCCP", *b"pHYs", *b"IDAT", *b"IEND"]
    );
    assert_eq!(strip_file_metadata("shot.png", &bytes), StripOutcome::Unchanged);

    // Corrupted CRC must pass through unchanged rather than risking corruption.
    let mut bad_crc = png.clone();
    let last = bad_crc.len() - 1;
    bad_crc[last] ^= 0xFF;
    assert_eq!(strip_file_metadata("bad.png", &bad_crc), StripOutcome::Unchanged);
}

#[test]
fn unsupported_extensions_and_oversized_inputs_return_unchanged() {
    assert!(supports_metadata_strip("a.jpg"));
    assert!(supports_metadata_strip("a.PNG"));
    assert!(supports_metadata_strip("a.docx"));
    assert!(!supports_metadata_strip("a.pdf"));
    assert!(!supports_metadata_strip("a.txt"));
    assert!(!supports_metadata_strip("noext"));
    assert_eq!(
        strip_file_metadata("notes.txt", b"hello"),
        StripOutcome::Unchanged
    );

    let too_big = vec![0u8; METADATA_STRIP_MAX_BYTES + 1];
    assert_eq!(strip_file_metadata("huge.jpg", &too_big), StripOutcome::Unchanged);
}
