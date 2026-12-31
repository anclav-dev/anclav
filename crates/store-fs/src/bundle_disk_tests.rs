use super::*;
use crate::bundle::disk::{available_bytes, import_error};

#[test]
fn oversized_sparse_disk_is_refused_in_both_directions_without_replacing_the_destination() {
    let tmp = tempfile::tempdir().unwrap();
    let layout = Layout::new(tmp.path().join("home"));
    let id = ProfileId::try_from("large").unwrap();
    fs::create_dir_all(layout.profile(&id)).unwrap();
    let len = MAX_DISK_BYTES + 1;
    File::create(layout.profile(&id).join(DISK_FILE))
        .unwrap()
        .set_len(len)
        .unwrap();
    let bundles = FsBundles::with_kdf(layout, FAST_KDF);
    let path = tmp.path().join("large.anclav");
    fs::write(&path, b"existing").unwrap();
    let err = bundles
        .write_bundle(WriteBundleRequest {
            profile_id: &id,
            out_path: &path,
            passphrase: "test-large-disk",
            manifest: &sample_manifest(false, true, len),
            profile: &sample_portable(),
            secrets: None,
            include_disk: true,
            user_data_path: None,
        })
        .unwrap_err();
    assert_eq!(err.downcast_ref::<BundleError>(), Some(&BundleError::TooLarge));
    assert_eq!(fs::read(path).unwrap(), b"existing");

    let mut header = vec![EntryCompression::Gzip as u8];
    header.extend_from_slice(&len.to_le_bytes());
    let err = bundles
        .unpack_disk_entry(
            &mut header.as_slice(),
            MAX_DISK_BYTES,
            BUNDLE_FORMAT_VERSION,
            available_bytes,
        )
        .map(|(_, bytes)| bytes)
        .unwrap_err();
    assert_eq!(err.downcast_ref::<BundleError>(), Some(&BundleError::TooLarge));
}

#[test]
#[ignore = "requires a filesystem that supports large sparse files"]
fn large_sparse_disk_round_trip() {
    large_disk_round_trip(BUNDLE_SPARSE_VERSION);
}

#[test]
#[ignore = "streams more than 64 GiB in each direction"]
fn large_legacy_disk_round_trip() {
    large_disk_round_trip(BUNDLE_FORMAT_VERSION);
}

fn large_disk_round_trip(version: u16) {
    use std::os::unix::fs::FileExt;
    let tmp = tempfile::tempdir().unwrap();
    let layout = Layout::new(tmp.path().join("home"));
    let id = ProfileId::try_from("large").unwrap();
    let copy = ProfileId::try_from("copy").unwrap();
    fs::create_dir_all(layout.profile(&id)).unwrap();
    let disk = File::create(layout.profile(&id).join(DISK_FILE)).unwrap();
    let offset = 64_u64 << 30;
    disk.write_all_at(b"tail", offset).unwrap();
    drop(disk);
    let bundles = FsBundles::with_kdf(layout.clone(), FAST_KDF);
    let path = tmp.path().join("large.anclav");
    bundles
        .write_bundle(WriteBundleRequest {
            profile_id: &id,
            out_path: &path,
            passphrase: "test-large-disk",
            manifest: &BundleManifest {
                format_version: version,
                ..sample_manifest(false, true, offset + 4)
            },
            profile: &sample_portable(),
            secrets: None,
            include_disk: true,
            user_data_path: None,
        })
        .unwrap();
    let bytes = fs::metadata(&path).unwrap().len();
    if version == BUNDLE_SPARSE_VERSION {
        assert!(bytes < 128 * 1024);
    }
    assert_eq!(
        bundles
            .inspect_bundle(&path, "test-large-disk")
            .unwrap()
            .format_version,
        version
    );
    let limit = anclav_domain::BundleImportOptions::default().disk_limit();
    let err = bundles
        .unpack_bundle(&path, "test-large-disk", limit)
        .unwrap_err();
    assert_eq!(
        err.downcast_ref::<BundleError>(),
        Some(&BundleError::LargeDiskConfirmationRequired)
    );
    let unpacked = bundles
        .unpack_bundle(&path, "test-large-disk", offset + 4)
        .unwrap();
    bundles.commit_disk(&copy, unpacked.disk.unwrap()).unwrap();
    let restored = File::open(layout.profile(&copy).join(DISK_FILE)).unwrap();
    assert_eq!(restored.metadata().unwrap().len(), offset + 4);
    let mut tail = [0; 4];
    restored.read_exact_at(&mut tail, offset).unwrap();
    assert_eq!(&tail, b"tail");
}

fn disk_entry(data: &[u8]) -> Vec<u8> {
    let mut wire = Vec::new();
    write_bytes_entry(&mut wire, EntryKind::Disk, EntryCompression::None, data).unwrap();
    wire
}

#[test]
fn low_space_before_or_during_import_removes_the_staged_disk() {
    use crate::disks::FREE_SPACE_HEADROOM_BYTES as RESERVE;
    let tmp = tempfile::tempdir().unwrap();
    let layout = Layout::new(tmp.path().join("home"));
    let bundles = FsBundles::with_kdf(layout.clone(), FAST_KDF);
    let wire = disk_entry(&vec![1; 128 * 1024]);
    for initial in [RESERVE - 1, RESERVE + 65536] {
        let mut reader = &wire[1..];
        let mut observed = Vec::new();
        let err = bundles
            .unpack_disk_entry(&mut reader, MAX_DISK_BYTES, BUNDLE_FORMAT_VERSION, |file| {
                observed.push(file.metadata()?.len());
                Ok(if observed.len() == 1 { initial } else { RESERVE })
            })
            .map_err(import_error)
            .map(|(_, len)| len)
            .unwrap_err();
        assert_eq!(
            err.downcast_ref::<BundleError>(),
            Some(&BundleError::InsufficientDiskSpace)
        );
        if initial < RESERVE {
            assert_eq!(observed, [0]);
            assert_eq!(reader, &wire[1..]);
        } else {
            assert_eq!(observed, [0, 65536]);
        }
        assert_eq!(fs::read_dir(layout.profiles()).unwrap().count(), 0);
    }
}

#[test]
fn sparse_holes_do_not_consume_the_write_budget() {
    use crate::disks::FREE_SPACE_HEADROOM_BYTES as RESERVE;
    let tmp = tempfile::tempdir().unwrap();
    let layout = Layout::new(tmp.path().join("home"));
    let bundles = FsBundles::with_kdf(layout.clone(), FAST_KDF);
    let mut data = vec![0; 256 * 1024];
    data[0] = 1;
    data[200 * 1024] = 2;
    let wire = disk_entry(&data);
    let (staged, len) = bundles
        .unpack_disk_entry(&mut &wire[1..], MAX_DISK_BYTES, BUNDLE_FORMAT_VERSION, |file| {
            Ok(RESERVE + 128 * 1024 - file.metadata()?.len())
        })
        .unwrap();
    assert_eq!(len, data.len() as u64);
    assert_eq!(fs::read(staged.path.as_ref().unwrap()).unwrap(), data);
}

// Build the stream directly because the exporter rejects inconsistent disk lengths.
fn disk_limit_fixture(path: &Path, declared: u64) {
    let header = BundleHeader::generate(FAST_KDF);
    let key = derive_key("test-disk-limit", &header).unwrap();
    let mut writer = AeadChunkWriter::new(File::create(path).unwrap(), &header, &key).unwrap();
    let manifest = serde_json::to_vec(&sample_manifest(false, true, declared)).unwrap();
    let profile = serde_json::to_vec(&sample_portable()).unwrap();
    write_bytes_entry(
        &mut writer,
        EntryKind::Manifest,
        EntryCompression::None,
        &manifest,
    )
    .unwrap();
    write_bytes_entry(&mut writer, EntryKind::Profile, EntryCompression::Gzip, &profile).unwrap();
    write_bytes_entry(&mut writer, EntryKind::Disk, EntryCompression::Gzip, &[1; 1024]).unwrap();
    write_end_marker(&mut writer).unwrap();
    writer.finish().unwrap();
}

#[test]
fn disk_decompression_is_bounded_by_approval_manifest_and_hard_limit() {
    use anclav_domain::BundleImportOptions;
    let tmp = tempfile::tempdir().unwrap();
    let layout = Layout::new(tmp.path().join("home"));
    fs::create_dir_all(layout.profiles()).unwrap();
    let bundles = FsBundles::with_kdf(layout.clone(), FAST_KDF);
    let path = tmp.path().join("disk.anclav");
    let default = BundleImportOptions::default().disk_limit();
    assert_eq!(default, 64 << 30);
    let approved = BundleImportOptions {
        approved_disk_bytes: Some(u64::MAX),
        ..Default::default()
    }
    .disk_limit();
    assert_eq!(approved, MAX_DISK_BYTES);
    for (declared, limit, expected) in [
        (default, default, BundleError::InvalidFormat),
        (MAX_DISK_BYTES, approved, BundleError::InvalidFormat),
        (default + 1, default, BundleError::LargeDiskConfirmationRequired),
        (1024, 1023, BundleError::LargeDiskConfirmationRequired),
        (MAX_DISK_BYTES + 1, u64::MAX, BundleError::TooLarge),
        (1023, default, BundleError::TooLarge),
        (1025, default, BundleError::InvalidFormat),
    ] {
        disk_limit_fixture(&path, declared);
        if declared > MAX_DISK_BYTES {
            let err = bundles.inspect_bundle(&path, "test-disk-limit").unwrap_err();
            assert_eq!(err.downcast_ref::<BundleError>(), Some(&BundleError::TooLarge));
        }
        let err = bundles
            .unpack_bundle(&path, "test-disk-limit", limit)
            .unwrap_err();
        assert_eq!(err.downcast_ref::<BundleError>(), Some(&expected));
        assert_eq!(fs::read_dir(layout.profiles()).unwrap().count(), 0);
    }
}

#[test]
fn gzip_output_over_the_declared_disk_size_aborts_even_for_sparse_zeros() {
    let tmp = tempfile::tempdir().unwrap();
    let layout = Layout::new(tmp.path().join("home"));
    let bundles = FsBundles::with_kdf(layout.clone(), FAST_KDF);
    let mut wire = Vec::new();
    write_bytes_entry(
        &mut wire,
        EntryKind::Disk,
        EntryCompression::Gzip,
        &vec![0; 128 * 1024],
    )
    .unwrap();
    wire[2..10].copy_from_slice(&1024_u64.to_le_bytes());
    let err = bundles
        .unpack_disk_entry(&mut &wire[1..], 1024, BUNDLE_FORMAT_VERSION, available_bytes)
        .map(|(_, len)| len)
        .unwrap_err();
    assert_eq!(err.downcast_ref::<BundleError>(), Some(&BundleError::TooLarge));
    assert_eq!(fs::read_dir(layout.profiles()).unwrap().count(), 0);
}

#[test]
#[ignore = "compares disk encodings on the same partially populated image"]
fn compare_sparse_disk_encodings() {
    for used in [30, 120, 216] {
        compare_disk_at_fill(used);
    }
}

fn compare_disk_at_fill(used: u64) {
    const BLOCKS: u64 = 240;
    use rand::RngCore;
    use std::os::unix::fs::FileExt;
    use std::time::Instant;

    let tmp = tempfile::tempdir().unwrap();
    let layout = Layout::new(tmp.path().join("home"));
    let id = ProfileId::try_from("source").unwrap();
    fs::create_dir_all(layout.profile(&id)).unwrap();
    let source = layout.profile(&id).join(DISK_FILE);
    let disk = File::create(&source).unwrap();
    let len = BLOCKS << 20;
    disk.set_len(len).unwrap();
    let mut rng = rand::rngs::StdRng::seed_from_u64(42);
    let mut data = vec![0; 1 << 20];
    for i in 0..used {
        rng.fill_bytes(&mut data);
        disk.write_all_at(&data, (i * BLOCKS / used) << 20).unwrap();
    }
    drop(disk);
    let bundles = FsBundles::with_kdf(layout.clone(), FAST_KDF);
    for version in [BUNDLE_FORMAT_VERSION, BUNDLE_SPARSE_VERSION] {
        let path = tmp.path().join("benchmark.anclav");
        let start = Instant::now();
        let bytes = bundles
            .write_bundle(WriteBundleRequest {
                profile_id: &id,
                out_path: &path,
                passphrase: "test-disk-benchmark",
                manifest: &BundleManifest {
                    format_version: version,
                    ..sample_manifest(false, true, len)
                },
                profile: &sample_portable(),
                secrets: None,
                include_disk: true,
                user_data_path: None,
            })
            .unwrap();
        let export = start.elapsed();
        let start = Instant::now();
        let unpacked = bundles.unpack_bundle(&path, "test-disk-benchmark", len).unwrap();
        let copy = ProfileId::try_from(format!("copy-{version}")).unwrap();
        bundles.commit_disk(&copy, unpacked.disk.unwrap()).unwrap();
        let import = start.elapsed();
        eprintln!("{used}/{BLOCKS} MiB v{version}: {bytes} bytes, export {export:?}, import {import:?}");
        let mut original = File::open(&source).unwrap();
        let mut restored = File::open(layout.profile(&copy).join(DISK_FILE)).unwrap();
        assert_eq!(restored.metadata().unwrap().len(), len);
        let mut check = vec![0; data.len()];
        for _ in 0..BLOCKS {
            Read::read_exact(&mut original, &mut data).unwrap();
            Read::read_exact(&mut restored, &mut check).unwrap();
            assert!(data == check, "disk content changed in v{version}");
        }
    }
}

#[test]
fn sparse_bundle_preserves_holes_and_enforces_space_on_resume() {
    use crate::disks::{FREE_SPACE_HEADROOM_BYTES, MIB};
    use std::os::unix::fs::FileExt;
    let tmp = tempfile::tempdir().unwrap();
    let layout = Layout::new(tmp.path().join("home"));
    let id = ProfileId::try_from("source").unwrap();
    fs::create_dir_all(layout.profile(&id)).unwrap();
    let source = layout.profile(&id).join(DISK_FILE);
    let disk = File::create(&source).unwrap();
    let len = 4 * MIB + 7;
    disk.write_all_at(b"head", 0).unwrap();
    disk.write_all_at(b"tail", len - 4).unwrap();
    drop(disk);
    let bundles = FsBundles::with_kdf(layout.clone(), FAST_KDF);
    let path = tmp.path().join("sparse.anclav");
    let manifest = BundleManifest {
        format_version: BUNDLE_SPARSE_VERSION,
        ..sample_manifest(false, true, len)
    };
    bundles
        .write_bundle(WriteBundleRequest {
            profile_id: &id,
            out_path: &path,
            passphrase: "sparse-test",
            manifest: &manifest,
            profile: &sample_portable(),
            secrets: None,
            include_disk: true,
            user_data_path: None,
        })
        .unwrap();
    assert_eq!(bundles.inspect_bundle(&path, "sparse-test").unwrap(), manifest);
    let copy = ProfileId::try_from("copy").unwrap();
    let unpacked = bundles.unpack_bundle(&path, "sparse-test", len).unwrap();
    bundles.commit_disk(&copy, unpacked.disk.unwrap()).unwrap();
    assert_eq!(
        fs::read(layout.profile(&copy).join(DISK_FILE)).unwrap(),
        fs::read(&source).unwrap()
    );

    let mut wire = Vec::new();
    sparse::write_disk(&mut wire, &File::open(source).unwrap(), len).unwrap();
    let err = bundles
        .unpack_disk_entry(&mut &wire[1..], len, BUNDLE_SPARSE_VERSION, |file| {
            Ok(if file.metadata()?.len() == 0 {
                FREE_SPACE_HEADROOM_BYTES + MIB
            } else {
                0
            })
        })
        .map_err(import_error)
        .map(|(_, len)| len)
        .unwrap_err();
    assert_eq!(
        err.downcast_ref::<BundleError>(),
        Some(&BundleError::InsufficientDiskSpace)
    );
    assert_eq!(fs::read_dir(layout.profiles()).unwrap().count(), 2);
}
