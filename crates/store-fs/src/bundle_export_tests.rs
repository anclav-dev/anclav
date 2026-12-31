use super::*;

#[test]
fn disk_resize_before_export_preserves_the_previous_bundle() {
    let tmp = tempfile::tempdir().unwrap();
    let layout = Layout::new(tmp.path().join("home"));
    let id = ProfileId::try_from("source").unwrap();
    fs::create_dir_all(layout.profile(&id)).unwrap();
    let disk = File::create(layout.profile(&id).join(DISK_FILE)).unwrap();
    let bundles = FsBundles::with_kdf(layout, FAST_KDF);
    let path = tmp.path().join("backup.anclav");
    fs::write(&path, b"previous").unwrap();
    let mut manifest = sample_manifest(false, true, 16);
    for version in [BUNDLE_FORMAT_VERSION, BUNDLE_SPARSE_VERSION] {
        manifest.format_version = version;
        for len in [21, 11] {
            disk.set_len(len).unwrap();
            let result = bundles.write_bundle(WriteBundleRequest {
                profile_id: &id,
                out_path: &path,
                passphrase: "test-resize",
                manifest: &manifest,
                profile: &sample_portable(),
                secrets: None,
                include_disk: true,
                user_data_path: None,
            });
            assert!(result.is_err(), "v{version} accepted {len} bytes");
            assert_eq!(fs::read(&path).unwrap(), b"previous");
            assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 2);
        }
    }
}

#[test]
fn disk_resize_during_export_aborts_both_formats() {
    // Change the source on the first write, after the exporter has checked its size.
    struct ResizeOnWrite<'a>(&'a File, u64);
    impl Write for ResizeOnWrite<'_> {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.set_len(self.1)?;
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let tmp = tempfile::tempdir().unwrap();
    let layout = Layout::new(tmp.path());
    let id = ProfileId::try_from("source").unwrap();
    fs::create_dir_all(layout.profile(&id)).unwrap();
    let disk = File::create(layout.profile(&id).join(DISK_FILE)).unwrap();
    let bundles = FsBundles::with_kdf(layout, FAST_KDF);
    let mut manifest = sample_manifest(false, true, 16);
    for version in [BUNDLE_FORMAT_VERSION, BUNDLE_SPARSE_VERSION] {
        manifest.format_version = version;
        for len in [21, 0] {
            disk.set_len(16).unwrap();
            let mut writer = ResizeOnWrite(&disk, len);
            let result = bundles.write_disk_entry(&mut writer, &id, &manifest);
            assert!(result.is_err(), "v{version} accepted {len} bytes");
            assert_eq!(disk.metadata().unwrap().len(), len);
        }
    }
}
