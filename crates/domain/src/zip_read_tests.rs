use std::io::{Cursor, Write};

use flate2::Compression;
use flate2::write::DeflateEncoder;

use super::*;

fn build_zip(entries: &[(&str, &[u8], bool)], comment: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut cd = Vec::new();
    for &(name, data, deflate) in entries {
        let local_offset = u32::try_from(out.len()).unwrap();
        let crc = crc32fast::hash(data);
        let (method, payload) = if deflate {
            let mut enc = DeflateEncoder::new(Vec::new(), Compression::fast());
            enc.write_all(data).unwrap();
            (ZIP_METHOD_DEFLATE, enc.finish().unwrap())
        } else {
            (ZIP_METHOD_STORED, data.to_vec())
        };
        let comp_len = u32::try_from(payload.len()).unwrap();
        let uncomp_len = u32::try_from(data.len()).unwrap();
        let name_len = u16::try_from(name.len()).unwrap();

        out.extend_from_slice(&ZIP_LFH_SIG.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&comp_len.to_le_bytes());
        out.extend_from_slice(&uncomp_len.to_le_bytes());
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&payload);

        cd.extend_from_slice(&ZIP_CD_SIG.to_le_bytes());
        cd.extend_from_slice(&((3u16 << 8) | 20u16).to_le_bytes());
        cd.extend_from_slice(&20u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&method.to_le_bytes());
        cd.extend_from_slice(&0u32.to_le_bytes());
        cd.extend_from_slice(&crc.to_le_bytes());
        cd.extend_from_slice(&comp_len.to_le_bytes());
        cd.extend_from_slice(&uncomp_len.to_le_bytes());
        cd.extend_from_slice(&name_len.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&((ZIP_UNIX_IFREG | 0o644) << 16).to_le_bytes());
        cd.extend_from_slice(&local_offset.to_le_bytes());
        cd.extend_from_slice(name.as_bytes());
    }
    let cd_offset = u32::try_from(out.len()).unwrap();
    let cd_size = u32::try_from(cd.len()).unwrap();
    let count = u16::try_from(entries.len()).unwrap();
    let comment_len = u16::try_from(comment.len()).unwrap();
    out.extend_from_slice(&cd);
    out.extend_from_slice(&ZIP_EOCD_SIG.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&comment_len.to_le_bytes());
    out.extend_from_slice(comment);
    out
}

#[test]
fn reads_stored_and_deflated_entries_from_slice_and_stream() {
    let raw_archive = build_zip(
        &[
            ("a.txt", b"hello stored", false),
            ("dir/b.txt", b"hello deflated repeated repeated repeated", true),
        ],
        b"trailing zip comment",
    );

    // Slice mode
    let eocd = find_eocd(&raw_archive).unwrap();
    assert_eq!(eocd.total_entries, 2);
    let cd = &raw_archive[eocd.cd_offset as usize..(eocd.cd_offset + eocd.cd_size) as usize];
    let (records, end) = parse_cd_entries(cd, 2).unwrap();
    assert_eq!(end, cd.len());
    let a = read_entry_bytes_from_slice(&raw_archive, ZipEntrySpec::from(records[0]), 1024).unwrap();
    assert_eq!(a, b"hello stored");

    // Streaming mode
    let total_len = raw_archive.len() as u64;
    let mut cursor = Cursor::new(raw_archive.as_slice());
    let (stream_eocd, stream_cd) = read_cd_from_reader(&mut cursor, total_len, 16, 4096).unwrap();
    assert_eq!(stream_eocd.total_entries, 2);
    let (stream_recs, _) = parse_cd_entries(&stream_cd, 2).unwrap();
    let b = read_entry_bytes_from_reader(&mut cursor, total_len, ZipEntrySpec::from(stream_recs[1]), 1024)
        .unwrap();
    assert_eq!(b, b"hello deflated repeated repeated repeated");
}

#[test]
fn rejects_crc_mismatch_size_bomb_and_path_collisions() {
    let raw_archive = build_zip(&[("a.txt", b"payload", true)], b"");
    let eocd = find_eocd(&raw_archive).unwrap();
    let cd = &raw_archive[eocd.cd_offset as usize..(eocd.cd_offset + eocd.cd_size) as usize];
    let (records, _) = parse_cd_entries(cd, 1).unwrap();
    let spec = ZipEntrySpec::from(records[0]);

    let bad_crc = read_entry_bytes_from_slice(
        &raw_archive,
        ZipEntrySpec {
            crc32: spec.crc32 ^ 1,
            ..spec
        },
        1024,
    );
    assert!(matches!(bad_crc, Err(ZipError::CrcMismatch)));

    let bomb = read_entry_bytes_from_slice(
        &raw_archive,
        ZipEntrySpec {
            uncomp_size: spec.uncomp_size - 1,
            ..spec
        },
        1024,
    );
    assert!(matches!(bomb, Err(ZipError::SizeMismatch)));

    let mut tracker = ZipPathTracker::with_capacity(4);
    tracker.record("a", false).unwrap();
    assert!(matches!(tracker.record("a", false), Err(ZipError::PathCollision)));
    assert!(matches!(
        tracker.record("a/b", false),
        Err(ZipError::PathCollision)
    ));
    tracker.record("dir/file", false).unwrap();
    assert!(matches!(
        tracker.record("dir", false),
        Err(ZipError::PathCollision)
    ));
}

#[test]
fn overflow_offsets_and_huge_entry_counts_never_panic() {
    assert_eq!(u16_le(b"ab", usize::MAX), None);
    assert_eq!(u32_le(b"abcd", usize::MAX), None);
    assert!(matches!(
        parse_cd_entries(&[], usize::MAX),
        Err(ZipError::Malformed)
    ));
}
