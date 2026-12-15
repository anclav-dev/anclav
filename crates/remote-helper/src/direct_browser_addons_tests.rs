#![allow(clippy::unwrap_used, clippy::panic, reason = "unit tests fail by panicking")]

use anclav_domain::Bytes;

use super::*;

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn make_stored_zip(entries: &[(&str, &[u8], u32)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut cd = Vec::new();
    for &(name, data, unix_mode) in entries {
        let offset = u32::try_from(out.len()).unwrap();
        let crc = crc32(data);
        let len = u32::try_from(data.len()).unwrap();
        let nlen = u16::try_from(name.len()).unwrap();
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&nlen.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(data);

        cd.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        cd.extend_from_slice(&[20, 3]);
        cd.extend_from_slice(&20u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u32.to_le_bytes());
        cd.extend_from_slice(&crc.to_le_bytes());
        cd.extend_from_slice(&len.to_le_bytes());
        cd.extend_from_slice(&len.to_le_bytes());
        cd.extend_from_slice(&nlen.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&(unix_mode << 16).to_le_bytes());
        cd.extend_from_slice(&offset.to_le_bytes());
        cd.extend_from_slice(name.as_bytes());
    }
    let cd_offset = u32::try_from(out.len()).unwrap();
    let cd_size = u32::try_from(cd.len()).unwrap();
    let count = u16::try_from(entries.len()).unwrap();
    out.extend_from_slice(&cd);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

fn upload_xpi(
    addons: &mut DirectAddons,
    home: &Path,
    id: &AddonId,
    zip: &[u8],
    sha256: String,
) -> Result<AddonAnswer, DataRefusal> {
    let AddonAnswer::Transfer { transfer } = addons.handle(
        home,
        AddonAsk::Begin {
            id: id.clone(),
            size: zip.len() as u64,
            sha256,
        },
    )?
    else {
        return Err(DataRefusal::Failed);
    };
    addons.handle(
        home,
        AddonAsk::Chunk {
            transfer,
            bytes: Bytes(zip.to_vec()),
        },
    )?;
    addons.handle(home, AddonAsk::Finish { transfer })
}

#[test]
fn rejects_bad_sha256_oversized_payload_and_zip_symlink_and_extracts_valid_xpi() {
    let dir = tempfile::tempdir().unwrap();
    let mut addons = DirectAddons::default();
    let id = AddonId::try_from("demo-ext").unwrap();
    let manifest = br#"{"manifest_version":2,"name":"Demo","version":"1.0"}"#;

    // 1. Oversized declared payload rejected on Begin.
    let oversized = addons.handle(
        dir.path(),
        AddonAsk::Begin {
            id: id.clone(),
            size: ADDON_BYTES_MAX as u64 + 1,
            sha256: "a".repeat(64),
        },
    );
    assert_eq!(oversized, Err(DataRefusal::Failed));

    // 2. Bad sha256 rejected on Finish.
    let valid_zip = make_stored_zip(&[("manifest.json", manifest, 0o100_644)]);
    assert_eq!(
        upload_xpi(&mut addons, dir.path(), &id, &valid_zip, "0".repeat(64)),
        Err(DataRefusal::Failed)
    );

    // 3. Zip containing a Unix symlink entry rejected safely.
    let symlink_zip = make_stored_zip(&[
        ("manifest.json", manifest, 0o100_644),
        ("evil", b"/etc/passwd", 0o120_777),
    ]);
    assert_eq!(
        upload_xpi(
            &mut addons,
            dir.path(),
            &id,
            &symlink_zip,
            sha256_hex(&symlink_zip)
        ),
        Err(DataRefusal::Failed)
    );
    assert!(!dir.path().join(BROWSER_ADDONS_DIR).join("demo-ext").exists());

    // 4. Valid `.xpi` installs cleanly.
    assert_eq!(
        upload_xpi(&mut addons, dir.path(), &id, &valid_zip, sha256_hex(&valid_zip)),
        Ok(AddonAnswer::Done)
    );
    assert!(
        dir.path()
            .join(BROWSER_ADDONS_DIR)
            .join("demo-ext/manifest.json")
            .is_file()
    );
}
