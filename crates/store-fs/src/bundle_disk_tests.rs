use super::*;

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
        })
        .unwrap_err();
    assert_eq!(err.downcast_ref::<BundleError>(), Some(&BundleError::TooLarge));
    assert_eq!(fs::read(path).unwrap(), b"existing");

    let mut header = vec![EntryCompression::Gzip as u8];
    header.extend_from_slice(&len.to_le_bytes());
    let err = bundles
        .unpack_disk_entry(&mut header.as_slice())
        .map(|(_, bytes)| bytes)
        .unwrap_err();
    assert_eq!(err.downcast_ref::<BundleError>(), Some(&BundleError::TooLarge));
}

#[test]
#[ignore = "streams more than 64 GiB in each direction"]
fn large_sparse_disk_round_trip() {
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
            manifest: &sample_manifest(false, true, offset + 4),
            profile: &sample_portable(),
            secrets: None,
            include_disk: true,
        })
        .unwrap();
    let unpacked = bundles.unpack_bundle(&path, "test-large-disk").unwrap();
    bundles.commit_disk(&copy, unpacked.disk.unwrap()).unwrap();
    let restored = File::open(layout.profile(&copy).join(DISK_FILE)).unwrap();
    assert_eq!(restored.metadata().unwrap().len(), offset + 4);
    let mut tail = [0; 4];
    restored.read_exact_at(&mut tail, offset).unwrap();
    assert_eq!(&tail, b"tail");
}
