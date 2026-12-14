use std::sync::atomic::AtomicBool;

use ruzstd::encoding::{CompressionLevel, compress_to_vec};

use super::*;
use crate::manifest::tests::{artifact, release};
use crate::manifest::{Packing, RELEASE_FILE, SIGNATURE_FILE, SigningKey, sha256_hex};
use crate::test_server::TestServer;
use crate::trust::{Pin, Trust};

const IMAGE: &str = "debian-13-20261210t071538z";

/// A release of `files` (name, bytes as published, packing), signed by `key`,
/// served as the address lays it out, with `latest` naming it.
fn publish(key: &SigningKey, files: &[(&str, Vec<u8>, Packing)]) -> (TestServer, Release, Vec<u8>) {
    serve(
        key,
        release(files.iter().map(|(n, b, p)| artifact(n, b, *p)).collect()),
        files,
    )
}

/// As `publish`, for a release made (or altered) by the caller.
fn serve(key: &SigningKey, r: Release, files: &[(&str, Vec<u8>, Packing)]) -> (TestServer, Release, Vec<u8>) {
    let bytes = r.to_bytes().unwrap();
    let sig = key.sign(&bytes);
    let mut served: Vec<(String, Vec<u8>)> = vec![
        (
            crate::fetch::LATEST_FILE.into(),
            format!("{IMAGE}\n").into_bytes(),
        ),
        (format!("{IMAGE}/{RELEASE_FILE}"), bytes.clone()),
        (format!("{IMAGE}/{SIGNATURE_FILE}"), sig.into_bytes()),
    ];
    for (a, (_, b, _)) in r.artifacts.iter().zip(files) {
        served.push((format!("{IMAGE}/{}", a.file()), b.clone()));
    }
    let refs: Vec<(&str, &[u8])> = served.iter().map(|(p, b)| (p.as_str(), b.as_slice())).collect();
    (TestServer::start(&refs), r, bytes)
}

fn releases(server: &TestServer, key: &SigningKey, pin: Option<Pin>) -> Releases {
    let trust = Trust {
        key: key.public_key(),
        pin,
    };
    Releases::new(&server.base, None, trust).unwrap()
}

fn get(r: &Releases, release: &Release, root: &Path) -> Result<PathBuf, ReleaseError> {
    r.download(release, root, &mut |_| {}, &AtomicBool::new(false))
}

#[test]
fn the_latest_signed_release_is_offered_and_another_key_or_pin_is_refused() {
    let (key, _) = SigningKey::generate().unwrap();
    let (server, r, bytes) = publish(&key, &[("vmlinuz", b"kernel".to_vec(), Packing::None)]);
    assert_eq!(releases(&server, &key, None).offer(7).unwrap(), r);
    let pin = Pin {
        image: IMAGE.into(),
        sha256: sha256_hex(&bytes),
    };
    assert_eq!(releases(&server, &key, Some(pin.clone())).offer(7).unwrap(), r);
    let (other, _) = SigningKey::generate().unwrap();
    assert!(matches!(
        releases(&server, &other, None).offer(7),
        Err(ReleaseError::BadSignature)
    ));
    let wrong_pin = Pin {
        sha256: sha256_hex(b"another"),
        ..pin
    };
    assert!(matches!(
        releases(&server, &key, Some(wrong_pin)).offer(7),
        Err(ReleaseError::NotPinned)
    ));
    assert!(matches!(
        releases(&server, &key, None).offer(8),
        Err(ReleaseError::OtherVersion {
            published: 7,
            wanted: 8
        })
    ));
    server.with(|s| s.files.remove(crate::fetch::LATEST_FILE));
    assert!(matches!(
        releases(&server, &key, None).offer(7),
        Err(ReleaseError::NotPublished(_))
    ));
}

#[test]
fn a_cut_download_goes_on_from_where_it_stopped() {
    let (key, _) = SigningKey::generate().unwrap();
    let disk: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    let files = [
        ("vmlinuz", b"kernel".to_vec(), Packing::None),
        ("rootfs.raw", disk.clone(), Packing::None),
    ];
    let (server, r, _) = publish(&key, &files);
    let releases = releases(&server, &key, None);
    let root = tempfile::tempdir().unwrap();
    server.with(|s| s.cut_after = Some((format!("{IMAGE}/rootfs.raw"), 100_000)));
    let mut seen = Vec::new();
    let first = releases.download(&r, root.path(), &mut |p| seen.push(p), &AtomicBool::new(false));
    assert!(first.is_err(), "the connection was cut");
    let part = root.path().join(IMAGE).join("rootfs.raw.part");
    assert_eq!(fs::metadata(&part).unwrap().len(), 100_000);
    assert!(seen.iter().all(|p| p.total == r.bytes() && p.done <= p.total));
    let dir = get(&releases, &r, root.path()).unwrap();
    assert_eq!(fs::read(dir.join("rootfs.raw")).unwrap(), disk);
    assert_eq!(fs::read(dir.join("vmlinuz")).unwrap(), b"kernel");
    assert!(!part.exists());
    let asked = server.with(|s| s.asked.clone());
    let disk_path = format!("{IMAGE}/rootfs.raw");
    assert_eq!(
        asked
            .iter()
            .filter(|(p, _)| *p == disk_path)
            .map(|(_, r)| *r)
            .collect::<Vec<_>>(),
        [None, Some(100_000)],
        "the second try asked for the rest only"
    );
    let kernel = format!("{IMAGE}/vmlinuz");
    assert_eq!(
        asked.iter().filter(|(p, _)| *p == kernel).count(),
        1,
        "a whole file is kept"
    );
}

#[test]
fn a_server_without_ranges_sends_it_again_whole() {
    let (key, _) = SigningKey::generate().unwrap();
    let disk = vec![5u8; 50_000];
    let (server, r, _) = publish(&key, &[("rootfs.raw", disk.clone(), Packing::None)]);
    let releases = releases(&server, &key, None);
    let root = tempfile::tempdir().unwrap();
    server.with(|s| {
        s.cut_after = Some((format!("{IMAGE}/rootfs.raw"), 10_000));
        s.no_ranges = true;
    });
    assert!(get(&releases, &r, root.path()).is_err());
    let dir = get(&releases, &r, root.path()).unwrap();
    assert_eq!(fs::read(dir.join("rootfs.raw")).unwrap(), disk);
}

#[test]
fn a_file_with_another_checksum_is_refused_and_fetched_again_next_time() {
    let (key, _) = SigningKey::generate().unwrap();
    let (server, r, _) = publish(&key, &[("initrd.img", b"initrd".to_vec(), Packing::None)]);
    let releases = releases(&server, &key, None);
    let path = format!("{IMAGE}/initrd.img");
    server.with(|s| s.files.insert(path.clone(), b"inXrd!".to_vec()));
    let root = tempfile::tempdir().unwrap();
    let err = get(&releases, &r, root.path()).unwrap_err();
    assert!(
        matches!(&err, ReleaseError::Damaged(n) if n == "initrd.img"),
        "{err}"
    );
    let dir = root.path().join(IMAGE);
    assert!(!dir.join("initrd.img").exists() && !dir.join("initrd.img.part").exists());
    server.with(|s| s.files.insert(path, b"too long, more than signed".to_vec()));
    assert!(matches!(
        get(&releases, &r, root.path()),
        Err(ReleaseError::Damaged(_))
    ));
    server.with(|s| s.files.insert(format!("{IMAGE}/initrd.img"), b"initrd".to_vec()));
    assert!(get(&releases, &r, root.path()).is_ok());
}

#[test]
fn a_packed_disk_is_unpacked_with_its_empty_space_as_holes() {
    let (key, _) = SigningKey::generate().unwrap();
    let mut disk = vec![0u8; 8 << 20];
    disk[..4096].fill(1);
    disk[(6 << 20)..(6 << 20) + 10].fill(2);
    let packed = compress_to_vec(disk.as_slice(), CompressionLevel::Fastest);
    let (server, r, _) = publish(&key, &[("rootfs.raw", packed, Packing::Zstd)]);
    let root = tempfile::tempdir().unwrap();
    let dir = get(&releases(&server, &key, None), &r, root.path()).unwrap();
    let out = dir.join("rootfs.raw");
    assert_eq!(fs::read(&out).unwrap(), disk);
    assert!(!dir.join("rootfs.raw.zst.part").exists());
    // APFS fills a skipped range at times (a nearly full volume does): the
    // unpacked file is held to what the volume does with a file left sparse.
    let probe = root.path().join("probe");
    let mut f = File::create(&probe).unwrap();
    f.write_all(&[1; 4096]).unwrap();
    f.set_len(disk.len() as u64).unwrap();
    f.sync_all().unwrap();
    let blocks = |p: &Path| std::os::unix::fs::MetadataExt::blocks(&fs::metadata(p).unwrap());
    assert!(
        blocks(&out) <= blocks(&probe) + 256,
        "{} blocks: the zeros were written",
        blocks(&out)
    );
}

#[test]
fn a_cancel_keeps_what_arrived_and_older_tries_are_cleared() {
    let (key, _) = SigningKey::generate().unwrap();
    let (server, r, _) = publish(&key, &[("vmlinuz", vec![1u8; 10_000], Packing::None)]);
    let root = tempfile::tempdir().unwrap();
    let stale = root.path().join("debian-13-20250101t000000z");
    fs::create_dir_all(&stale).unwrap();
    let cancel = AtomicBool::new(true);
    let err = releases(&server, &key, None)
        .download(&r, root.path(), &mut |_| {}, &cancel)
        .unwrap_err();
    assert!(matches!(err, ReleaseError::Cancelled));
    assert!(!stale.exists(), "another release's files went");
    assert!(root.path().join(IMAGE).join("vmlinuz.part").exists());
}

#[test]
fn plain_http_is_refused_except_to_this_computer_and_https_is_all_that_leaves_it() {
    let (key, _) = SigningKey::generate().unwrap();
    let new = |base: &str| {
        Releases::new(
            base,
            None,
            Trust {
                key: key.public_key(),
                pin: None,
            },
        )
    };
    for bad in [
        "http://example.com/images",
        "http://127.0.0.1.example.com",
        "http://localhost@example.com",
        "http://localhost:80@example.com",
        "http://127.0.0.1:80@example.com",
        "http://[::1]@example.com",
        "http://[::1]example.com",
        "https://user@example.com/images",
        "https://example.com/images?foo=bar",
        "https:///images",
        "ftp://example.com",
        "example.com",
    ] {
        assert!(matches!(new(bad), Err(ReleaseError::Malformed(_))), "{bad}");
    }
    for good in [
        "https://example.com/images",
        "http://127.0.0.1:8080",
        "http://[::1]:80/x",
        "http://localhost",
    ] {
        assert!(new(good).is_ok(), "{good}");
    }
}

#[test]
fn a_redirect_from_this_computers_own_address_is_not_followed() {
    let (key, _) = SigningKey::generate().unwrap();
    let (server, ..) = publish(&key, &[("vmlinuz", b"kernel".to_vec(), Packing::None)]);
    server.with(|s| {
        s.redirects.insert(
            crate::fetch::LATEST_FILE.into(),
            "http://example.invalid/latest".into(),
        )
    });
    let err = releases(&server, &key, None).offer(7).unwrap_err();
    assert!(matches!(err, ReleaseError::Network(_)), "{err}");
    assert_eq!(
        server.with(|s| s.asked.len()),
        1,
        "nothing was asked of the redirect's target"
    );
}

#[test]
fn a_packed_file_that_unpacks_past_its_signed_size_or_to_another_file_is_refused() {
    let (key, _) = SigningKey::generate().unwrap();
    let disk = vec![7u8; 1 << 20];
    let packed = compress_to_vec(disk.as_slice(), CompressionLevel::Fastest);
    let files = [("rootfs.raw", packed, Packing::Zstd)];
    for (bytes, sha, name) in [
        (disk.len() as u64 - 1, None, "longer than signed"),
        (disk.len() as u64 + 1, None, "shorter than signed"),
        (disk.len() as u64, Some(sha256_hex(b"another")), "another file"),
    ] {
        let mut r = release(files.iter().map(|(n, b, p)| artifact(n, b, *p)).collect());
        let u = r.artifacts[0].unpacked.as_mut().unwrap();
        u.bytes = bytes;
        if let Some(sha) = sha {
            u.sha256 = sha;
        }
        let (server, r, _) = serve(&key, r, &files);
        let root = tempfile::tempdir().unwrap();
        let err = get(&releases(&server, &key, None), &r, root.path()).unwrap_err();
        assert!(
            matches!(&err, ReleaseError::Damaged(n) if n == "rootfs.raw"),
            "{name}: {err}"
        );
        let dir = root.path().join(IMAGE);
        assert!(!dir.join("rootfs.raw").exists(), "{name}");
        assert!(!dir.join("rootfs.raw.unpacking").exists(), "{name}: no leftover");
    }
}

#[test]
fn a_download_that_does_not_fit_the_disk_is_refused_before_any_byte_is_fetched() {
    let (key, _) = SigningKey::generate().unwrap();
    let disk = vec![0u8; 4 << 20];
    let packed = compress_to_vec(disk.as_slice(), CompressionLevel::Fastest);
    let (server, r, _) = publish(&key, &[("rootfs.raw", packed.clone(), Packing::Zstd)]);
    let mut releases = releases(&server, &key, None);
    let root = tempfile::tempdir().unwrap();
    // Room for the file and its unpacked copy, but not the margin.
    releases.free_space = |_| Some(8 << 20);
    let err = get(&releases, &r, root.path()).unwrap_err();
    let ReleaseError::NoSpace { need, free } = err else {
        unreachable!("{err}");
    };
    assert_eq!(free, 8 << 20);
    assert_eq!(need, FREE_SPACE_MARGIN + packed.len() as u64 + disk.len() as u64);
    assert!(server.with(|s| s.asked.is_empty()), "nothing was fetched");
    releases.free_space = |_| Some(FREE_SPACE_MARGIN + (5 << 20));
    assert!(
        get(&releases, &r, root.path()).is_ok(),
        "room for it all and the margin is enough"
    );
    releases.free_space = |_| None;
    assert!(
        get(&releases, &r, root.path()).is_ok(),
        "a volume that cannot be asked is not refused"
    );
}

#[test]
fn a_range_the_server_refuses_starts_that_file_again() {
    let (key, _) = SigningKey::generate().unwrap();
    let disk: Vec<u8> = (0..200_000u32).map(|i| (i % 241) as u8).collect();
    let (server, r, _) = publish(&key, &[("rootfs.raw", disk.clone(), Packing::None)]);
    let releases = releases(&server, &key, None);
    let root = tempfile::tempdir().unwrap();
    server.with(|s| s.cut_after = Some((format!("{IMAGE}/rootfs.raw"), 50_000)));
    assert!(get(&releases, &r, root.path()).is_err());
    server.with(|s| s.range_refused = true);
    let dir = get(&releases, &r, root.path()).unwrap();
    assert_eq!(fs::read(dir.join("rootfs.raw")).unwrap(), disk);
    let asked: Vec<_> = server.with(|s| s.asked.iter().map(|(_, r)| *r).collect());
    assert_eq!(
        asked,
        [None, Some(50_000), None],
        "the refused range, then the whole file"
    );
}

#[test]
fn invalid_image_ids_are_refused_before_network_or_disk_io() {
    let (key, _) = SigningKey::generate().unwrap();
    let (server, mut r, _) = publish(&key, &[("vmlinuz", b"kernel".to_vec(), Packing::None)]);
    let rel = releases(&server, &key, None);
    let root = tempfile::tempdir().unwrap();
    for bad in ["", "../evil", "debian-13-2026/../../x"] {
        assert!(
            matches!(rel.release(bad), Err(ReleaseError::Malformed(_))),
            "{bad}"
        );
        r.image = bad.into();
        assert!(matches!(
            get(&rel, &r, root.path()),
            Err(ReleaseError::Malformed(_))
        ));
    }
    assert!(server.with(|s| s.asked.is_empty()), "nothing was requested");
}

#[test]
fn a_missing_pinned_release_falls_through_to_other_version() {
    let (key, _) = SigningKey::generate().unwrap();
    let (server, _, _) = publish(&key, &[("vmlinuz", b"kernel".to_vec(), Packing::None)]);
    let missing_pin = Pin {
        image: "debian-13-20250101t000000z".into(),
        sha256: sha256_hex(b"old"),
    };
    let err = releases(&server, &key, Some(missing_pin)).offer(8).unwrap_err();
    assert!(
        matches!(
            err,
            ReleaseError::OtherVersion {
                published: 7,
                wanted: 8
            }
        ),
        "{err}"
    );
}
