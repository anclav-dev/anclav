use std::io::Read;

use ruzstd::encoding::{CompressionLevel, compress_to_vec};

use super::*;

pub(crate) fn release(artifacts: Vec<Artifact>) -> Release {
    Release {
        format: FORMAT,
        image: "debian-13-20261210t071538z".into(),
        guest_protocol: 7,
        arch: None,
        artifacts,
    }
}

/// The artifact whose published file is `bytes`; a packed one says what it
/// unpacks to, as the release writer reads it off the file.
pub(crate) fn artifact(name: &str, bytes: &[u8], packing: Packing) -> Artifact {
    let unpacked = match packing {
        Packing::None => None,
        Packing::Zstd => {
            let mut whole = Vec::new();
            ruzstd::decoding::StreamingDecoder::new(bytes)
                .unwrap()
                .read_to_end(&mut whole)
                .unwrap();
            Some(Unpacked {
                bytes: whole.len() as u64,
                sha256: sha256_hex(&whole),
            })
        }
    };
    Artifact {
        name: name.into(),
        version: "debian-13-20261210t071538z".into(),
        bytes: bytes.len() as u64,
        sha256: sha256_hex(bytes),
        packing,
        unpacked,
    }
}

#[test]
fn a_signed_release_reads_back_with_its_key() {
    let (key, secret) = SigningKey::generate().unwrap();
    let r = release(vec![artifact("vmlinuz", b"kernel", Packing::None)]);
    let bytes = r.to_bytes().unwrap();
    let sig = key.sign(&bytes);
    assert_eq!(key.public_key().verify(&bytes, &sig).unwrap(), r);
    let again = SigningKey::from_text(&secret).unwrap();
    assert_eq!(again.public_key(), key.public_key(), "the secret text is the key");
    let public = PublicKey::parse(&key.public_key().to_text()).unwrap();
    assert!(public.verify(&bytes, &sig).is_ok());
}

#[test]
fn a_changed_byte_or_another_key_is_refused() {
    let (key, _) = SigningKey::generate().unwrap();
    let (other, _) = SigningKey::generate().unwrap();
    let bytes = release(vec![artifact("vmlinuz", b"kernel", Packing::None)])
        .to_bytes()
        .unwrap();
    let sig = key.sign(&bytes);
    let mut tampered = bytes.clone();
    let at = tampered.iter().position(|&b| b == b'7').unwrap();
    tampered[at] = b'8';
    assert!(matches!(
        key.public_key().verify(&tampered, &sig),
        Err(ReleaseError::BadSignature)
    ));
    assert!(matches!(
        other.public_key().verify(&bytes, &sig),
        Err(ReleaseError::BadSignature)
    ));
    assert!(matches!(
        key.public_key().verify(&bytes, "not base64"),
        Err(ReleaseError::BadSignature)
    ));
}

#[test]
fn a_signed_release_with_unsafe_names_or_another_format_is_still_refused() {
    let (key, _) = SigningKey::generate().unwrap();
    let check = |r: &Release| {
        let bytes = r.to_bytes().unwrap();
        key.public_key().verify(&bytes, &key.sign(&bytes))
    };
    let packed = compress_to_vec(b"disk".as_slice(), CompressionLevel::Fastest);
    let good = artifact("rootfs.raw", &packed, Packing::Zstd);
    assert_eq!(good.file(), "rootfs.raw.zst");
    assert!(check(&release(vec![good.clone()])).is_ok());
    for name in ["../rootfs.raw", ".hidden", "a/b", ""] {
        let mut a = good.clone();
        a.name = name.into();
        assert!(
            matches!(check(&release(vec![a])), Err(ReleaseError::Malformed(_))),
            "{name:?}"
        );
    }
    assert!(
        check(&release(vec![good.clone(), good.clone()])).is_err(),
        "a file twice"
    );
    assert!(check(&release(vec![])).is_err(), "no files");
    let mut unbounded = good.clone();
    unbounded.unpacked = None;
    assert!(
        check(&release(vec![unbounded])).is_err(),
        "a packed file without its unpacked size"
    );
    let mut odd = artifact("vmlinuz", b"kernel", Packing::None);
    odd.unpacked = good.unpacked.clone();
    assert!(
        check(&release(vec![odd])).is_err(),
        "an unpacked size on a file not packed"
    );
    let mut short = good.clone();
    short.sha256 = "abc".into();
    assert!(check(&release(vec![short])).is_err());
    let mut later = release(vec![good.clone()]);
    later.format = FORMAT + 1;
    assert!(check(&later).is_err());
    let mut outside = release(vec![good]);
    outside.image = "../profiles".into();
    assert!(check(&outside).is_err());
}

#[test]
fn a_release_signed_for_another_architecture_is_refused_one_without_is_taken() {
    let (key, _) = SigningKey::generate().unwrap();
    let mut r = release(vec![artifact("vmlinuz", b"kernel", Packing::None)]);
    // Published before the field existed: its exact bytes still verify.
    let bytes = r.to_bytes().unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("arch"));
    let old = key.public_key().verify(&bytes, &key.sign(&bytes)).unwrap();
    assert!(old.check_arch("x86_64").is_ok() && old.check_arch("aarch64").is_ok());

    r.arch = Some("aarch64".into());
    let bytes = r.to_bytes().unwrap();
    let signed = key.public_key().verify(&bytes, &key.sign(&bytes)).unwrap();
    assert!(signed.check_arch("aarch64").is_ok());
    assert!(matches!(
        signed.check_arch("x86_64"),
        Err(ReleaseError::Malformed(_))
    ));

    r.arch = Some("riscv64".into());
    let bytes = r.to_bytes().unwrap();
    assert!(matches!(
        key.public_key().verify(&bytes, &key.sign(&bytes)),
        Err(ReleaseError::Malformed(_))
    ));
}

#[test]
fn a_file_hashes_as_its_bytes_do() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("f");
    let data = vec![7u8; HASH_CHUNK + 3];
    fs_write(&path, &data);
    assert_eq!(sha256_of_file(&path).unwrap(), sha256_hex(&data));
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

fn fs_write(path: &Path, data: &[u8]) {
    std::fs::write(path, data).unwrap();
}
