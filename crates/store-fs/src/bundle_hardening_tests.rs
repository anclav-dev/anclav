//! Hardening tests for v1/v2/v3 bundle export and import validation:
//! two-pass symlink chain filtering (both orders), `.ssh` entry/mode rules,
//! non-zero tar trailing bytes, 0-byte v2 disk rejection, gzip frame trailing bytes,
//! and interrupted-restore recovery during `disk_info`.

use std::io::{Cursor, Write};

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use sha2::{Digest, Sha256};
use tar::{Archive, Builder, EntryType, Header};

use super::*;
use crate::bundle::userdata::validate_tar_gz_file;

fn tar_bytes(add: impl FnOnce(&mut Builder<Vec<u8>>)) -> Vec<u8> {
    let mut b = Builder::new(Vec::new());
    add(&mut b);
    b.into_inner().unwrap()
}

fn add_file(b: &mut Builder<Vec<u8>>, path: &str, mode: u32, data: &[u8]) {
    let mut h = Header::new_gnu();
    h.set_entry_type(EntryType::Regular);
    h.set_mode(mode);
    h.set_size(data.len() as u64);
    b.append_data(&mut h, path, data).unwrap();
}

fn add_dir(b: &mut Builder<Vec<u8>>, path: &str, mode: u32) {
    let mut h = Header::new_gnu();
    h.set_entry_type(EntryType::Directory);
    h.set_mode(mode);
    h.set_size(0);
    b.append_data(&mut h, path, io::empty()).unwrap();
}

fn add_link(b: &mut Builder<Vec<u8>>, path: &str, target: &str) {
    let mut h = Header::new_gnu();
    h.set_entry_type(EntryType::Symlink);
    h.set_mode(0o777);
    h.set_size(0);
    b.append_link(&mut h, path, target).unwrap();
}

fn gzip_file(path: &Path, raw: &[u8]) -> File {
    let file = File::create(path).unwrap();
    let mut gz = GzEncoder::new(file, Compression::fast());
    gz.write_all(raw).unwrap();
    gz.finish().unwrap();
    File::open(path).unwrap()
}

fn assert_invalid_tar(file: &mut File) {
    assert_eq!(
        validate_tar_gz_file(file).unwrap_err().downcast_ref::<BundleError>(),
        Some(&BundleError::InvalidFormat)
    );
}

#[test]
fn live_export_drops_chained_symlinks_in_both_orders_and_produces_importable_archive() {
    let tmp = tempfile::tempdir().unwrap();
    let bundles = FsBundles::with_kdf(Layout::new(tmp.path().join("home")), FAST_KDF);

    // Order 1: `a -> b` appears BEFORE `b -> dir` (previously produced an unimportable archive).
    let order_ab = tar_bytes(|b| {
        add_dir(b, "./dir", 0o755);
        add_file(b, "./dir/f.txt", 0o644, b"hello");
        add_link(b, "./a", "b");
        add_link(b, "./a_sub", "b/f.txt");
        add_link(b, "./b", "dir");
    });
    // Order 2: `b -> dir` appears BEFORE `a -> b`.
    let order_ba = tar_bytes(|b| {
        add_dir(b, "./dir", 0o755);
        add_file(b, "./dir/f.txt", 0o644, b"hello");
        add_link(b, "./b", "dir");
        add_link(b, "./a", "b");
        add_link(b, "./a_sub", "b/f.txt");
    });

    for (label, raw) in [("a-before-b", order_ab), ("b-before-a", order_ba)] {
        let res = bundles.stage_live_user_data(&mut Cursor::new(raw));
        assert!(res.is_ok(), "{label} failed: {res:?}");
        let staged = res.unwrap();
        let mut f = File::open(staged.path().unwrap()).unwrap();
        assert_eq!(validate_tar_gz_file(&mut f).unwrap(), 5);
        let mut archive = Archive::new(GzDecoder::new(&mut f));
        let names: Vec<String> = archive
            .entries()
            .unwrap()
            .map(|e| e.unwrap().path().unwrap().to_string_lossy().into_owned())
            .collect();
        assert!(names.contains(&"b".to_owned()), "{label}: {names:?}");
        assert!(!names.contains(&"a".to_owned()), "{label}: {names:?}");
        assert!(!names.contains(&"a_sub".to_owned()), "{label}: {names:?}");
    }
}

#[test]
fn tar_validator_rejects_non_dir_ssh_group_writable_ssh_and_nonzero_trailing_bytes() {
    let tmp = tempfile::tempdir().unwrap();

    // `.ssh` as a regular file must be rejected.
    let ssh_file = tar_bytes(|b| add_file(b, ".ssh", 0o600, b"not a dir"));
    assert_invalid_tar(&mut gzip_file(&tmp.path().join("ssh-file.tgz"), &ssh_file));

    // `.ssh` directory with group-writable mode `0o775` (Debian 002 umask) must be rejected.
    let ssh_775 = tar_bytes(|b| add_dir(b, ".ssh", 0o775));
    assert_invalid_tar(&mut gzip_file(&tmp.path().join("ssh-775.tgz"), &ssh_775));

    // `.ssh` directory with `0o700` and `0o755` are accepted.
    for ok_mode in [0o700, 0o755] {
        let ssh_ok = tar_bytes(|b| add_dir(b, ".ssh", ok_mode));
        let mut f = gzip_file(&tmp.path().join(format!("ssh-{ok_mode:o}.tgz")), &ssh_ok);
        assert_eq!(validate_tar_gz_file(&mut f).unwrap(), 0);
    }

    // Non-zero trailing bytes after tar EOF zero blocks (tar smuggling) must be rejected.
    let mut smuggled = tar_bytes(|b| add_file(b, "ok.txt", 0o644, b"ok"));
    smuggled.extend_from_slice(b"smuggled-payload");
    assert_invalid_tar(&mut gzip_file(&tmp.path().join("smuggled.tgz"), &smuggled));

    // Live export clamps `.ssh` `0o775` to `0o755` and skips non-directory `.ssh`.
    let bundles = FsBundles::with_kdf(Layout::new(tmp.path().join("live")), FAST_KDF);
    let raw_775 = tar_bytes(|b| {
        add_dir(b, "./.ssh", 0o775);
        add_file(b, "./.ssh/config", 0o600, b"Host foo\n");
    });
    let staged = bundles.stage_live_user_data(&mut Cursor::new(raw_775)).unwrap();
    let mut f = File::open(staged.path().unwrap()).unwrap();
    let mut archive = Archive::new(GzDecoder::new(&mut f));
    let ssh_entry = archive.entries().unwrap().next().unwrap().unwrap();
    assert_eq!(ssh_entry.header().mode().unwrap() & 0o777, 0o755);
}

#[test]
fn unpack_and_inspect_reject_zero_byte_and_sub_sector_v2_disk() {
    let tmp = tempfile::tempdir().unwrap();
    let layout = Layout::new(tmp.path().join("home"));
    let bundles = FsBundles::with_kdf(layout.clone(), FAST_KDF);
    let path = tmp.path().join("zero-v2.anclav");

    for bad_len in [0u64, 511u64] {
        let mut header = BundleHeader::generate(FAST_KDF);
        header.version = BUNDLE_SPARSE_VERSION;
        let key = derive_key("zero-disk-pass", &header).unwrap();
        let mut writer = AeadChunkWriter::new(File::create(&path).unwrap(), &header, &key).unwrap();
        let manifest = BundleManifest {
            format_version: BUNDLE_SPARSE_VERSION,
            ..sample_manifest(false, true, bad_len)
        };
        let manifest_bytes = serde_json::to_vec(&manifest).unwrap();
        let profile_bytes = serde_json::to_vec(&sample_portable()).unwrap();
        write_bytes_entry(
            &mut writer,
            EntryKind::Manifest,
            EntryCompression::None,
            &manifest_bytes,
        )
        .unwrap();
        write_bytes_entry(
            &mut writer,
            EntryKind::Profile,
            EntryCompression::Gzip,
            &profile_bytes,
        )
        .unwrap();
        writer.write_all(&[EntryKind::Disk as u8]).unwrap();
        writer.write_all(&bad_len.to_le_bytes()).unwrap();
        write_end_marker(&mut writer).unwrap();
        writer.finish().unwrap();

        let err = bundles
            .unpack_bundle(&path, "zero-disk-pass", MAX_DISK_BYTES)
            .unwrap_err();
        assert_eq!(
            err.downcast_ref::<BundleError>(),
            Some(&BundleError::InvalidFormat),
            "bad_len={bad_len}"
        );
    }
}

#[test]
fn gzip_stream_entry_rejects_trailing_bytes_buffered_inside_frame() {
    let payload = b"hello world";
    let mut gz_buf = Vec::new();
    {
        let mut gz = GzEncoder::new(&mut gz_buf, Compression::fast());
        gz.write_all(payload).unwrap();
        gz.finish().unwrap();
    }
    // Append trailing garbage inside the same 64 KiB frame right after the gzip trailer.
    gz_buf.extend_from_slice(b"EXTRA");
    let digest: [u8; 32] = Sha256::digest(payload).into();
    let mut wire = Vec::new();
    wire.push(EntryKind::Profile as u8);
    wire.push(EntryCompression::Gzip as u8);
    wire.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    wire.extend_from_slice(&(u32::try_from(gz_buf.len()).unwrap()).to_le_bytes());
    wire.extend_from_slice(&gz_buf);
    wire.extend_from_slice(&0u32.to_le_bytes());
    wire.extend_from_slice(&digest);

    let mut cur = Cursor::new(&wire);
    assert_eq!(read_entry_kind(&mut cur), Ok(EntryKind::Profile));
    assert_eq!(
        read_entry_to_vec(&mut cur, MAX_PROFILE_BYTES),
        Err(BundleError::InvalidPassphraseOrCorrupt)
    );
}

#[test]
fn disk_info_recovers_interrupted_restore_backup() {
    let tmp = tempfile::tempdir().unwrap();
    let layout = Layout::new(tmp.path().join("home"));
    let id = ProfileId::try_from("recover-info").unwrap();
    let dir = layout.profile(&id);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(".pre-restore-backup-1"), vec![0xAB; 4096]).unwrap();

    let bundles = FsBundles::with_kdf(layout, FAST_KDF);
    let info = bundles.disk_info(&id).unwrap().expect("recovered disk");
    assert_eq!(info.logical_bytes, 4096);
    assert!(dir.join(DISK_FILE).is_file());
    assert!(!dir.join(".pre-restore-backup-1").exists());
}

#[test]
fn symlink_parent_dir_traversal_through_symlink_is_rejected_and_filtered() {
    // Crafted archive: `dir/link -> ..` and `escape -> dir/link/../../etc/passwd`
    // (lexically cancels to `etc/passwd`, but traverses `dir/link` before `..`).
    let mut gz_escape = Vec::new();
    {
        let raw = tar_bytes(|b| {
            add_dir(b, "./dir", 0o755);
            add_link(b, "./dir/link", "..");
            add_link(b, "./escape", "dir/link/../../etc/passwd");
        });
        let mut gz = GzEncoder::new(&mut gz_escape, Compression::fast());
        gz.write_all(&raw).unwrap();
        gz.finish().unwrap();
    }
    let tmp = tempfile::tempdir().unwrap();
    let p1 = tmp.path().join("escape.tar.gz");
    fs::write(&p1, &gz_escape).unwrap();
    assert_eq!(
        validate_tar_gz_file(&mut File::open(&p1).unwrap())
            .unwrap_err()
            .downcast_ref::<BundleError>(),
        Some(&BundleError::InvalidFormat),
        "validator must reject .. traversal through another symlink"
    );

    // Crafted archive targeting `.ssh/authorized_keys` via `a/b -> .` + `a/b/../.ssh/authorized_keys`.
    let mut gz_ssh = Vec::new();
    {
        let raw = tar_bytes(|b| {
            add_dir(b, "./a", 0o755);
            add_link(b, "./a/b", ".");
            add_link(b, "./ssh_leak", "a/b/../.ssh/authorized_keys");
        });
        let mut gz = GzEncoder::new(&mut gz_ssh, Compression::fast());
        gz.write_all(&raw).unwrap();
        gz.finish().unwrap();
    }
    let p2 = tmp.path().join("ssh_leak.tar.gz");
    fs::write(&p2, &gz_ssh).unwrap();
    assert_eq!(
        validate_tar_gz_file(&mut File::open(&p2).unwrap())
            .unwrap_err()
            .downcast_ref::<BundleError>(),
        Some(&BundleError::InvalidFormat),
        "validator must reject .. traversal reaching .ssh through another symlink"
    );

    // Live exporter filters out `escape` while keeping safe entries and producing a valid archive.
    let bundles = FsBundles::with_kdf(Layout::new(tmp.path().join("home")), FAST_KDF);
    let raw = tar_bytes(|b| {
        add_dir(b, "./dir", 0o755);
        add_link(b, "./dir/link", "..");
        add_link(b, "./escape", "dir/link/../../etc/passwd");
        add_file(b, "./ok.txt", 0o644, b"ok");
    });
    let staged = bundles.stage_live_user_data(&mut Cursor::new(raw)).unwrap();
    let mut f = File::open(staged.path().unwrap()).unwrap();
    assert_eq!(validate_tar_gz_file(&mut f).unwrap(), 2);
}
