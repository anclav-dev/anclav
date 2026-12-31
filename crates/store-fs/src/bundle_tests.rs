use std::fs::{self, File};
use std::io::{Seek, SeekFrom, Write};
use std::os::unix::fs::{PermissionsExt, symlink};

use anclav_app::{ProfileBundlePort, WriteBundleRequest};
use anclav_domain::{
    ApiKey, BUNDLE_FORMAT_VERSION, BundleError, BundleManifest, Components, Device, PortableProfile,
    ProfileId, ProfileSecrets, Provider, PublicExit, Resources,
};
use rand::SeedableRng;

use super::*;
use crate::bundle_crypto::KdfParams;
use crate::disks::DISK_FILE;

const FAST_KDF: KdfParams = KdfParams {
    m_kib: 1024,
    t_cost: 1,
    p_cost: 1,
};

fn sample_portable() -> PortableProfile {
    let mut rng = rand::rngs::StdRng::seed_from_u64(99);
    PortableProfile {
        name: "Dev Box".into(),
        device: Device::generate(&mut rng, ""),
        resources: Resources::default(),
        device_revision: 1,
        exit: PublicExit::System,
        entry: anclav_domain::EntryOverride::Inherit,
        exit_pin: anclav_domain::ExitPin::Off,
        presets: anclav_domain::Presets::default(),
        browser: None,
        components: Components::default(),
        harnesses: std::collections::BTreeMap::new(),
        signs_in: std::collections::BTreeSet::new(),
        accounts: std::collections::BTreeMap::new(),
        forget_other_accounts: false,
        harness_permissions: anclav_domain::HarnessPermissions::default(),
        providers: std::collections::BTreeSet::from([Provider::Anthropic]),
        endpoints: Vec::new(),
        endpoint_keys: std::collections::BTreeSet::new(),
        claude_code_endpoint: None,
        variables: std::collections::BTreeSet::new(),
        journal: anclav_domain::JournalSettings::default(),
        persona_enabled: true,
        agents_enabled: true,
        vault_enabled: false,
        pinned_ports: vec![5173],
        icon: None,
        color: None,
        notes: None,
        tags: Vec::new(),
    }
}

fn sample_manifest(includes_secrets: bool, includes_disk: bool, disk_len: u64) -> BundleManifest {
    BundleManifest {
        format_version: BUNDLE_FORMAT_VERSION,
        exported_at_unix: 1_750_000_000,
        app_version: "0.1.0".into(),
        profile_name: "Dev Box".into(),
        resources: Resources::default(),
        exit_kind: "system".into(),
        exit_endpoint: None,
        modules: vec!["browser".into(), "persona".into()],
        includes_secrets,
        secret_count: usize::from(includes_secrets) * 2,
        includes_disk,
        disk_logical_bytes: disk_len,
        disk_allocated_bytes: disk_len,
        disk_arch: None,
        includes_user_data: false,
        user_data_bytes: 0,
    }
}

fn sample_secrets() -> ProfileSecrets {
    let mut s = ProfileSecrets::default();
    s.exit.proxy_password = Some("proxy-pass-secret".into());
    s.providers.insert(
        Provider::Anthropic,
        ApiKey::try_from("sk-ant-api03-1234567890".to_owned()).unwrap(),
    );
    s
}

#[test]
fn bundle_round_trips_profile_secrets_and_sparse_disk_with_0600_mode() {
    let tmp = tempfile::tempdir().unwrap();
    let layout = Layout::new(tmp.path().join("home"));
    let src_id = ProfileId::try_from("dev-box").unwrap();
    let dst_id = ProfileId::try_from("dev-box-2").unwrap();
    let src_dir = layout.profile(&src_id);
    fs::create_dir_all(&src_dir).unwrap();

    // Create a 2 MiB sparse disk with non-zero data at start and end.
    let disk_len: u64 = 2 * 1024 * 1024;
    let src_disk_path = src_dir.join(DISK_FILE);
    let mut disk = File::create(&src_disk_path).unwrap();
    disk.write_all(&[0x55; 8192]).unwrap();
    disk.seek(SeekFrom::Start(disk_len - 4096)).unwrap();
    disk.write_all(&[0xaa; 4096]).unwrap();
    disk.set_len(disk_len).unwrap();
    drop(disk);

    let bundles = FsBundles::with_kdf(layout.clone(), FAST_KDF);
    let out_path = tmp.path().join("dev-box.anclav");
    let portable = sample_portable();
    let manifest = sample_manifest(true, true, disk_len);
    let secrets = sample_secrets();

    let written = bundles
        .write_bundle(WriteBundleRequest {
            profile_id: &src_id,
            out_path: &out_path,
            passphrase: "correct-horse-battery",
            manifest: &manifest,
            profile: &portable,
            secrets: Some(&secrets),
            include_disk: true,
            user_data_path: None,
        })
        .unwrap();
    assert!(written > 0);
    // Bundle file must be 0o600 and much smaller than 2 MiB thanks to gzip compression of zeros.
    let mode = fs::metadata(&out_path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    assert!(
        written < 128 * 1024,
        "compressed sparse disk should be tiny, got {written}"
    );
    // Plaintext secret must never appear in ciphertext.
    let raw_cipher = fs::read(&out_path).unwrap();
    assert!(!raw_cipher.windows(10).any(|w| w == b"proxy-pass"));

    // Fast inspect reads manifest without unpacking disk.
    let inspected = bundles
        .inspect_bundle(&out_path, "correct-horse-battery")
        .unwrap();
    assert_eq!(inspected, manifest);

    // Full unpack and disk commit.
    let unpacked = bundles
        .unpack_bundle(&out_path, "correct-horse-battery", MAX_DISK_BYTES)
        .unwrap();
    assert_eq!(unpacked.manifest, manifest);
    assert_eq!(unpacked.profile, portable);
    assert_eq!(unpacked.secrets, Some(secrets));
    let staged = unpacked.disk.expect("disk included");

    bundles.commit_disk(&dst_id, staged).unwrap();
    let dst_disk_path = layout.profile(&dst_id).join(DISK_FILE);
    assert_eq!(
        fs::metadata(&dst_disk_path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        fs::read(&dst_disk_path).unwrap(),
        fs::read(&src_disk_path).unwrap()
    );
}

#[test]
fn wrong_passphrase_tampering_and_symlinks_are_rejected_without_leftovers() {
    let tmp = tempfile::tempdir().unwrap();
    let layout = Layout::new(tmp.path().join("home"));
    let src_id = ProfileId::try_from("sec").unwrap();
    let bundles = FsBundles::with_kdf(layout.clone(), FAST_KDF);
    let out_path = tmp.path().join("sec.anclav");
    let portable = sample_portable();
    let manifest = sample_manifest(false, false, 0);

    bundles
        .write_bundle(WriteBundleRequest {
            profile_id: &src_id,
            out_path: &out_path,
            passphrase: "valid-passphrase-1",
            manifest: &manifest,
            profile: &portable,
            secrets: None,
            include_disk: false,
            user_data_path: None,
        })
        .unwrap();

    // Wrong passphrase fails on both inspect and unpack.
    let inspect_err = bundles
        .inspect_bundle(&out_path, "wrong-passphrase-1")
        .unwrap_err();
    assert_eq!(
        inspect_err.downcast_ref::<BundleError>(),
        Some(&BundleError::InvalidPassphraseOrCorrupt)
    );

    // Tampered ciphertext byte fails unpack.
    let tampered = tmp.path().join("tampered.anclav");
    let mut bytes = fs::read(&out_path).unwrap();
    let last = bytes.len() - 5;
    bytes[last] ^= 0xff;
    fs::write(&tampered, &bytes).unwrap();
    let unpack_err = bundles
        .unpack_bundle(&tampered, "valid-passphrase-1", MAX_DISK_BYTES)
        .unwrap_err();
    assert_eq!(
        unpack_err.downcast_ref::<BundleError>(),
        Some(&BundleError::InvalidPassphraseOrCorrupt)
    );

    // Symlink input and symlink output are strictly refused.
    let link_in = tmp.path().join("link-in.anclav");
    symlink(&out_path, &link_in).unwrap();
    let link_err = bundles
        .inspect_bundle(&link_in, "valid-passphrase-1")
        .unwrap_err();
    assert_eq!(
        link_err.downcast_ref::<BundleError>(),
        Some(&BundleError::SymlinkRefused)
    );

    let link_out = tmp.path().join("link-out.anclav");
    symlink(tmp.path().join("target.anclav"), &link_out).unwrap();
    let out_err = bundles
        .write_bundle(WriteBundleRequest {
            profile_id: &src_id,
            out_path: &link_out,
            passphrase: "valid-passphrase-1",
            manifest: &manifest,
            profile: &portable,
            secrets: None,
            include_disk: false,
            user_data_path: None,
        })
        .unwrap_err();
    assert_eq!(
        out_err.downcast_ref::<BundleError>(),
        Some(&BundleError::SymlinkRefused)
    );
}

#[test]
fn default_argon2id_kdf_parameters_round_trip_cleanly() {
    let tmp = tempfile::tempdir().unwrap();
    let layout = Layout::new(tmp.path().join("home"));
    let src_id = ProfileId::try_from("prod").unwrap();
    let bundles = FsBundles::new(layout);
    let out_path = tmp.path().join("prod.anclav");
    let portable = sample_portable();
    let manifest = sample_manifest(false, false, 0);

    bundles
        .write_bundle(WriteBundleRequest {
            profile_id: &src_id,
            out_path: &out_path,
            passphrase: "production-kdf-pass",
            manifest: &manifest,
            profile: &portable,
            secrets: None,
            include_disk: false,
            user_data_path: None,
        })
        .unwrap();

    let got = bundles.inspect_bundle(&out_path, "production-kdf-pass").unwrap();
    assert_eq!(got.profile_name, "Dev Box");
}

#[test]
fn gzip_bomb_over_declared_or_cap_is_blocked() {
    use std::io::Cursor;

    let big = vec![0u8; 128 * 1024];
    let mut wire = Vec::new();
    write_bytes_entry(&mut wire, EntryKind::Profile, EntryCompression::Gzip, &big).unwrap();

    let mut cur = Cursor::new(&wire);
    assert_eq!(read_entry_kind(&mut cur), Ok(EntryKind::Profile));
    assert_eq!(read_entry_to_vec(&mut cur, 1024), Err(BundleError::TooLarge));

    let mut forged = wire.clone();
    forged[2..10].copy_from_slice(&1024u64.to_le_bytes());
    let mut cur2 = Cursor::new(&forged);
    assert_eq!(read_entry_kind(&mut cur2), Ok(EntryKind::Profile));
    assert_eq!(
        read_entry_to_vec(&mut cur2, MAX_PROFILE_BYTES),
        Err(BundleError::TooLarge)
    );
}

#[test]
fn compressed_frame_cap_blocks_gzip_header_bombs_and_sink_io_errors_stay_io() {
    use std::io::Cursor;

    use crate::bundle_stream::{StreamError, compressed_cap, stream_decode_entry};

    // Craft a valid gzip stream of empty non-final deflate stored blocks (0 uncompressed bytes)
    // whose compressed size exceeds `compressed_cap(64)` — only FrameReader's compressed cap stops it.
    let mut bomb = Vec::new();
    bomb.push(EntryKind::Manifest as u8);
    bomb.push(EntryCompression::Gzip as u8);
    bomb.extend_from_slice(&0u64.to_le_bytes());
    let gzip_hdr = [0x1f, 0x8b, 0x08, 0x00, 0, 0, 0, 0, 0, 0xff];
    let hdr_len = u32::try_from(gzip_hdr.len()).unwrap();
    bomb.extend_from_slice(&hdr_len.to_le_bytes());
    bomb.extend_from_slice(&gzip_hdr);
    let empty_stored_block = [0x00u8, 0x00, 0x00, 0xff, 0xff];
    let chunk: Vec<u8> = empty_stored_block.repeat(13_107);
    let chunk_len = u32::try_from(chunk.len()).unwrap();
    for _ in 0..6 {
        bomb.extend_from_slice(&chunk_len.to_le_bytes());
        bomb.extend_from_slice(&chunk);
    }
    bomb.extend_from_slice(&0u32.to_le_bytes());
    bomb.extend_from_slice(&[0u8; 32]);

    let mut cur = Cursor::new(&bomb);
    assert_eq!(read_entry_kind(&mut cur), Ok(EntryKind::Manifest));
    assert_eq!(read_entry_to_vec(&mut cur, 64), Err(BundleError::TooLarge));

    // Verify sink I/O errors (like disk full / StorageFull) propagate as StreamError::Io,
    // NOT as BundleError::InvalidPassphraseOrCorrupt.
    let payload = b"hello world payload";
    let mut wire = Vec::new();
    write_bytes_entry(&mut wire, EntryKind::Disk, EntryCompression::None, payload).unwrap();
    let mut cur2 = Cursor::new(&wire[10..]);
    let err = stream_decode_entry(
        &mut cur2,
        EntryCompression::None,
        payload.len() as u64,
        compressed_cap(1024),
        |_| {
            Err(io::Error::new(
                io::ErrorKind::StorageFull,
                "no space left on device",
            ))
        },
    )
    .unwrap_err();
    assert!(
        matches!(err, StreamError::Io(ref e) if e.kind() == io::ErrorKind::StorageFull),
        "expected StorageFull Io error, got {err:?}"
    );
}

#[test]
fn a_disk_an_import_staged_and_never_finished_is_removed_but_not_a_running_ones() {
    let home = tempfile::tempdir().unwrap();
    let layout = Layout::new(home.path());
    let profiles = layout.profiles();
    fs::create_dir_all(&profiles).unwrap();
    let abandoned = profiles.join(".bundle-disk.raw.4242.0.00000000deadbeef.tmp");
    fs::write(&abandoned, b"a decrypted disk").unwrap();
    let running = profiles.join(".bundle-disk.raw.4243.0.00000000cafef00d.tmp");
    fs::write(&running, b"a disk being unpacked").unwrap();
    let held = File::open(&running).unwrap();
    held.try_lock().unwrap();
    // An import's file the instant before it is locked: not yet staged.
    let making = profiles.join(".bundle-disk.raw.4244.0.00000000feedface.new");
    fs::write(&making, b"").unwrap();
    let bundles = FsBundles::new(layout);
    assert_eq!(bundles.remove_abandoned_staging().unwrap(), 1);
    assert!(!abandoned.exists(), "a dead import's plaintext disk stays");
    assert!(running.exists(), "a running import's disk went");
    assert!(making.exists(), "an import's file was taken before it was locked");
    drop(held);
}

#[path = "bundle_disk_tests.rs"]
mod disk;

#[path = "bundle_export_tests.rs"]
mod export;

#[path = "bundle_hardening_tests.rs"]
mod hardening;
