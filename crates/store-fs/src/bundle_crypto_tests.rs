use std::io::{Cursor, Read, Write};

use anclav_domain::BundleError;

use super::*;

const FAST_KDF: KdfParams = KdfParams {
    m_kib: 1024,
    t_cost: 1,
    p_cost: 1,
};

fn round_trip_bytes(plaintext: &[u8], pw: &str) -> Vec<u8> {
    let header = BundleHeader::generate(FAST_KDF);
    let key = derive_key(pw, &header).unwrap();
    let mut writer = AeadChunkWriter::new(Vec::new(), &header, &key).unwrap();
    writer.write_all(plaintext).unwrap();
    writer.finish().unwrap()
}

fn decrypt_all(bytes: &[u8], pw: &str) -> Result<Vec<u8>, BundleError> {
    let mut cursor = Cursor::new(bytes);
    let (header, raw) = BundleHeader::read_from(&mut cursor)?;
    let key = derive_key(pw, &header)?;
    let mut reader = AeadChunkReader::new(cursor, &header, raw, &key);
    let mut out = Vec::new();
    reader.read_to_end(&mut out).map_err(io_to_bundle_err)?;
    reader.verify_eof()?;
    Ok(out)
}

#[test]
fn streaming_aead_round_trips_across_chunk_boundaries() {
    for size in [
        0,
        1,
        17,
        CHUNK_PLAINTEXT_LEN - 1,
        CHUNK_PLAINTEXT_LEN,
        CHUNK_PLAINTEXT_LEN + 1,
        200_000,
    ] {
        let input: Vec<u8> = (0..size).map(|i| u8::try_from(i % 251).unwrap()).collect();
        let enc = round_trip_bytes(&input, "test-passphrase");
        let dec = decrypt_all(&enc, "test-passphrase").unwrap();
        assert_eq!(dec, input, "size={size}");
    }
}

#[test]
fn wrong_passphrase_tampered_header_and_truncation_are_rejected() {
    let input = vec![0x42; CHUNK_PLAINTEXT_LEN + 100];
    let enc = round_trip_bytes(&input, "good-passphrase");

    assert_eq!(
        decrypt_all(&enc, "bad-passphrase"),
        Err(BundleError::InvalidPassphraseOrCorrupt)
    );

    let mut bad_header = enc.clone();
    bad_header[30] ^= 0x01;
    assert_eq!(
        decrypt_all(&bad_header, "good-passphrase"),
        Err(BundleError::InvalidPassphraseOrCorrupt)
    );

    let truncated = &enc[..enc.len() - 32];
    assert_eq!(
        decrypt_all(truncated, "good-passphrase"),
        Err(BundleError::InvalidPassphraseOrCorrupt)
    );

    let mut trailing = enc.clone();
    trailing.push(0x00);
    assert_eq!(
        decrypt_all(&trailing, "good-passphrase"),
        Err(BundleError::InvalidPassphraseOrCorrupt)
    );
}

#[test]
fn over_budget_kdf_headers_are_rejected_before_running_argon2() {
    // Exceeds per-parameter memory cap (512 MiB > 256 MiB).
    let too_much_mem = BundleHeader::generate(KdfParams {
        m_kib: 524_288,
        t_cost: 1,
        p_cost: 1,
    })
    .encode();
    assert_eq!(
        BundleHeader::read_from(&mut Cursor::new(&too_much_mem)),
        Err(BundleError::InvalidFormat)
    );

    // Individual params in range (256 MiB, t=16), but combined work = 4 GiB-passes > 1 GiB-pass cap.
    let too_much_work = BundleHeader::generate(KdfParams {
        m_kib: 262_144,
        t_cost: 16,
        p_cost: 1,
    })
    .encode();
    assert_eq!(
        BundleHeader::read_from(&mut Cursor::new(&too_much_work)),
        Err(BundleError::InvalidFormat)
    );

    // Default params (64 MiB * 3 = 192 MiB-passes) remain well within budget.
    let default_hdr = BundleHeader::generate(KdfParams::default()).encode();
    assert!(BundleHeader::read_from(&mut Cursor::new(&default_hdr)).is_ok());
}

#[test]
fn rejects_unknown_bundle_magic() {
    let hdr = BundleHeader::generate(FAST_KDF);
    let mut bad = hdr.encode();
    assert_eq!(&bad[0..8], b"ANCLAV\0\0");
    bad[0..8].copy_from_slice(b"BADMAGIC");
    assert!(matches!(
        BundleHeader::read_from(&mut Cursor::new(&bad)),
        Err(BundleError::InvalidFormat)
    ));
}
