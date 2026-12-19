use std::io::Write;

use flate2::Compression;
use flate2::write::DeflateEncoder;

use super::*;

/// Builds a minimal ZIP archive with optional Unix mode per entry.
fn make_zip(files: &[(&str, &[u8], bool, u32)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut cd = Vec::new();
    for &(name, data, deflate, unix_mode) in files {
        let offset = u32::try_from(out.len()).unwrap();
        let crc = crc32fast::hash(data);
        let comp = if deflate {
            let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
            enc.write_all(data).unwrap();
            enc.finish().unwrap()
        } else {
            data.to_vec()
        };
        let method: u16 = if deflate { METHOD_DEFLATE } else { METHOD_STORED };
        let name_b = name.as_bytes();
        out.extend_from_slice(&LFH_SIG.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&u32::try_from(comp.len()).unwrap().to_le_bytes());
        out.extend_from_slice(&u32::try_from(data.len()).unwrap().to_le_bytes());
        out.extend_from_slice(&u16::try_from(name_b.len()).unwrap().to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name_b);
        out.extend_from_slice(&comp);

        cd.extend_from_slice(&CD_SIG.to_le_bytes());
        cd.extend_from_slice(&[20, MADE_BY_UNIX]);
        cd.extend_from_slice(&20u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&method.to_le_bytes());
        cd.extend_from_slice(&0u32.to_le_bytes());
        cd.extend_from_slice(&crc.to_le_bytes());
        cd.extend_from_slice(&u32::try_from(comp.len()).unwrap().to_le_bytes());
        cd.extend_from_slice(&u32::try_from(data.len()).unwrap().to_le_bytes());
        cd.extend_from_slice(&u16::try_from(name_b.len()).unwrap().to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&(unix_mode << 16).to_le_bytes());
        cd.extend_from_slice(&offset.to_le_bytes());
        cd.extend_from_slice(name_b);
    }
    let cd_offset = u32::try_from(out.len()).unwrap();
    let cd_size = u32::try_from(cd.len()).unwrap();
    out.extend_from_slice(&cd);
    out.extend_from_slice(&EOCD_SIG.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    let n = u16::try_from(files.len()).unwrap();
    out.extend_from_slice(&n.to_le_bytes());
    out.extend_from_slice(&n.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    crate::fixtures_out::save(&format!("xpi-{}.xpi", out.len()), &out);
    out
}

#[test]
fn inspects_and_extracts_stored_and_deflated_xpi() {
    let manifest = br#"{"name":"Test Ext","version":"1.2.3","permissions":["tabs"]}"#;
    let zip = make_zip(&[
        ("manifest.json", manifest, true, 0o100_644),
        ("js/", b"", false, 0o040_755),
        ("js/bg.js", b"console.log(1);", false, 0o100_644),
    ]);
    let (parsed, sha) = inspect_xpi(&zip).unwrap();
    assert_eq!(parsed.name, "Test Ext");
    assert_eq!(parsed.version, "1.2.3");
    assert_eq!(parsed.permissions, ["tabs"]);
    assert_eq!(sha.len(), 64);

    let mut extracted = Vec::new();
    extract_xpi::<()>(&zip, |path, bytes| {
        extracted.push((path.to_owned(), bytes.to_vec()));
        Ok(())
    })
    .unwrap()
    .unwrap();
    assert_eq!(extracted.len(), 2);
    assert_eq!(extracted[1].0, "js/bg.js");
    assert_eq!(extracted[1].1, b"console.log(1);");
}

#[test]
fn rejects_zipslip_symlinks_and_bad_crc() {
    let manifest = br#"{"name":"Bad","version":"1.0"}"#;
    let zipslip = make_zip(&[
        ("manifest.json", manifest, false, 0o100_644),
        ("../escape.txt", b"pwn", false, 0o100_644),
    ]);
    assert_eq!(inspect_xpi(&zipslip), Err(AddonError::UnsafeArchive));

    let symlink = make_zip(&[
        ("manifest.json", manifest, false, 0o100_644),
        ("link", b"/etc/passwd", false, 0o120_777),
    ]);
    assert_eq!(inspect_xpi(&symlink), Err(AddonError::UnsafeArchive));

    let mut corrupted = make_zip(&[("manifest.json", manifest, false, 0o100_644)]);
    // LFH is 30 bytes + 13 bytes ("manifest.json") = 43; flip inside payload.
    corrupted[45] ^= 0xff;
    assert_eq!(inspect_xpi(&corrupted), Err(AddonError::BadManifest));
}

#[test]
fn rejects_duplicate_entries_and_file_directory_collisions() {
    let manifest = br#"{"name":"Dup","version":"1.0"}"#;
    let dup_file = make_zip(&[
        ("manifest.json", manifest, false, 0o100_644),
        ("manifest.json", manifest, false, 0o100_644),
    ]);
    assert_eq!(inspect_xpi(&dup_file), Err(AddonError::UnsafeArchive));

    let file_then_dir = make_zip(&[
        ("manifest.json", manifest, false, 0o100_644),
        ("js", b"not a dir", false, 0o100_644),
        ("js/bg.js", b"1", false, 0o100_644),
    ]);
    assert_eq!(inspect_xpi(&file_then_dir), Err(AddonError::UnsafeArchive));

    let dir_then_file = make_zip(&[
        ("manifest.json", manifest, false, 0o100_644),
        ("js/bg.js", b"1", false, 0o100_644),
        ("js", b"collision", false, 0o100_644),
    ]);
    assert_eq!(inspect_xpi(&dir_then_file), Err(AddonError::UnsafeArchive));
}

#[test]
fn rejects_oversized_manifest_and_locale_messages() {
    // Deflated zeroes compress to a few KiB while exceeding MANIFEST_BYTES_MAX.
    let big = vec![b' '; MANIFEST_BYTES_MAX + 1];
    let big_manifest = make_zip(&[("manifest.json", &big, true, 0o100_644)]);
    assert_eq!(inspect_xpi(&big_manifest), Err(AddonError::TooLarge));

    let ok_manifest = br#"{"name":"__MSG_extName__","version":"1.0"}"#;
    let big_messages = make_zip(&[
        ("manifest.json", ok_manifest, false, 0o100_644),
        ("_locales/en/messages.json", &big, true, 0o100_644),
    ]);
    assert_eq!(inspect_xpi(&big_messages), Err(AddonError::TooLarge));
}
