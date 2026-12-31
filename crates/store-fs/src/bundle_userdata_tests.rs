//! Unit and security tests for cross-OS portable user-data (`$HOME`) bundles (format v3).

use std::fs::{self, File};
use std::io::Cursor;
use std::path::Path;

use anclav_app::{ProfileBundlePort, WriteBundleRequest};
use anclav_domain::{
    BUNDLE_FORMAT_VERSION, BUNDLE_USER_DATA_VERSION, BundleError, BundleManifest, Components, Device,
    ProfileId, Resources,
};
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use tar::{Archive, Builder, EntryType, Header};

use super::tar_check::{normalize_rel_path, validate_tar_gz_file};
use super::{PENDING_USER_DATA_FILE, is_safe_relative_symlink, should_include_home_path};
use crate::bundle::FsBundles;
use crate::bundle_crypto::KdfParams;
use crate::layout::Layout;

const FAST_KDF: KdfParams = KdfParams {
    m_kib: 1_024,
    t_cost: 1,
    p_cost: 1,
};

fn build_tar_bytes(add: impl FnOnce(&mut Builder<Vec<u8>>)) -> Vec<u8> {
    let mut builder = Builder::new(Vec::new());
    add(&mut builder);
    builder.into_inner().unwrap()
}

fn append_file(builder: &mut Builder<Vec<u8>>, path: &str, mode: u32, data: &[u8]) {
    let mut hdr = Header::new_gnu();
    hdr.set_entry_type(EntryType::Regular);
    hdr.set_mode(mode);
    hdr.set_size(data.len() as u64);
    builder.append_data(&mut hdr, path, data).unwrap();
}

fn append_symlink(builder: &mut Builder<Vec<u8>>, path: &str, target: &str) {
    let mut hdr = Header::new_gnu();
    hdr.set_entry_type(EntryType::Symlink);
    hdr.set_mode(0o777);
    hdr.set_size(0);
    builder.append_link(&mut hdr, path, target).unwrap();
}

fn gzip_to_file(path: &Path, tar_bytes: &[u8]) -> File {
    let file = File::create(path).unwrap();
    let mut gz = GzEncoder::new(file, Compression::fast());
    std::io::Write::write_all(&mut gz, tar_bytes).unwrap();
    gz.finish().unwrap();
    File::open(path).unwrap()
}

fn sample_portable() -> anclav_domain::PortableProfile {
    anclav_domain::PortableProfile {
        name: "Cross OS".into(), device: Device::generate(&mut rand::rng(), "dev"),
        resources: Resources::default(), device_revision: 1, exit: anclav_domain::PublicExit::System,
        entry: anclav_domain::EntryOverride::Inherit, exit_pin: anclav_domain::ExitPin::Off,
        presets: anclav_domain::Presets::default(), browser: None, components: Components::default(),
        harnesses: std::collections::BTreeMap::new(), signs_in: std::collections::BTreeSet::new(),
        accounts: std::collections::BTreeMap::new(), forget_other_accounts: false,
        harness_permissions: anclav_domain::HarnessPermissions::default(),
        providers: std::collections::BTreeSet::new(), endpoints: Vec::new(),
        endpoint_keys: std::collections::BTreeSet::new(), claude_code_endpoint: None,
        variables: std::collections::BTreeSet::new(), journal: anclav_domain::JournalSettings::default(),
        persona_enabled: false, agents_enabled: true, vault_enabled: false, pinned_ports: Vec::new(),
        icon: None, color: None, notes: None, tags: Vec::new(),
    }
}

#[test]
fn home_filter_keeps_browser_profile_and_drops_caches_and_authorized_keys() {
    assert!(should_include_home_path(".local/share/browser/cookies.sqlite"));
    assert!(should_include_home_path(".local/share/browser/places.sqlite"));
    assert!(should_include_home_path(".local/share/browser-addons/ext/manifest.json"));
    assert!(should_include_home_path(".claude/settings.json"));
    assert!(should_include_home_path(".ssh/id_ed25519"));
    assert!(should_include_home_path("work/project/main.rs"));

    assert!(!should_include_home_path(".ssh/authorized_keys"));
    assert!(!should_include_home_path(".cache/pip/wheel"));
    assert!(!should_include_home_path(".local/share/Trash/files/old"));
    assert!(!should_include_home_path(".local/share/browser/cache2/entries/abc"));
    assert!(!should_include_home_path(".local/share/browser/startupCache/x"));
    assert!(!should_include_home_path(".local/share/browser/.parentlock"));
}

#[test]
fn path_and_symlink_validators_block_traversal_and_authorized_keys() {
    assert_eq!(normalize_rel_path(Path::new("./.bashrc")), Some(".bashrc".into()));
    assert_eq!(normalize_rel_path(Path::new("/etc/passwd")), None);
    assert_eq!(normalize_rel_path(Path::new("../escape")), None);
    assert_eq!(normalize_rel_path(Path::new("a/../../escape")), None);
    assert_eq!(normalize_rel_path(Path::new(".ssh/authorized_keys")), None);

    assert!(is_safe_relative_symlink(Path::new("a/link"), Path::new("../b")));
    assert!(is_safe_relative_symlink(Path::new("link"), Path::new("sub/file")));
    assert!(!is_safe_relative_symlink(Path::new("link"), Path::new("/etc/passwd")));
    assert!(!is_safe_relative_symlink(Path::new("a/link"), Path::new("../../etc")));
    assert!(!is_safe_relative_symlink(
        Path::new("a/link"),
        Path::new("../.ssh/authorized_keys")
    ));
}

#[test]
fn tar_validator_rejects_setuid_and_escaping_symlink() {
    let dir = tempfile::tempdir().unwrap();
    let assert_invalid = |f: &mut File| {
        assert_eq!(
            validate_tar_gz_file(f).unwrap_err().downcast_ref::<BundleError>(),
            Some(&BundleError::InvalidFormat)
        );
    };
    let bad_mode = build_tar_bytes(|b| append_file(b, "bin/helper", 0o4755, b"hi"));
    assert_invalid(&mut gzip_to_file(&dir.path().join("setuid.tgz"), &bad_mode));
    let bad_link = build_tar_bytes(|b| append_symlink(b, "sub/escape", "../../etc/shadow"));
    assert_invalid(&mut gzip_to_file(&dir.path().join("escape.tgz"), &bad_link));

    // P0 #1: concatenated multi-member gzip must be rejected even if member 1 is benign.
    let m1 = build_tar_bytes(|b| append_file(b, "ok.txt", 0o644, b"ok"));
    let m2 = build_tar_bytes(|b| append_file(b, ".ssh/authorized_keys", 0o600, b"evil"));
    let multi_path = dir.path().join("multi.tgz");
    {
        let mut f = File::create(&multi_path).unwrap();
        let mut g1 = GzEncoder::new(&mut f, Compression::fast());
        std::io::Write::write_all(&mut g1, &m1).unwrap();
        g1.finish().unwrap();
        let mut g2 = GzEncoder::new(&mut f, Compression::fast());
        std::io::Write::write_all(&mut g2, &m2).unwrap();
        g2.finish().unwrap();
    }
    assert_invalid(&mut File::open(&multi_path).unwrap());

    // P0 #2: symlink chain (s -> sub, s/pwn) and symlink to .ssh must be rejected.
    let chain = build_tar_bytes(|b| {
        append_symlink(b, "s", "sub");
        append_file(b, "s/pwn", 0o644, b"hi");
    });
    assert_invalid(&mut gzip_to_file(&dir.path().join("chain.tgz"), &chain));
    let ssh_link = build_tar_bytes(|b| append_symlink(b, "alias", ".ssh"));
    assert_invalid(&mut gzip_to_file(&dir.path().join("ssh_link.tgz"), &ssh_link));
}

#[test]
fn live_stage_v3_bundle_round_trip_and_pending_apply_work_and_retry_on_failure() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let bundles = FsBundles::with_kdf(layout.clone(), FAST_KDF);
    let src_id = ProfileId::try_from("mac-box").unwrap();
    let dst_id = ProfileId::try_from("win-box").unwrap();

    let raw_tar = build_tar_bytes(|b| {
        append_file(b, "./.local/share/browser/cookies.sqlite", 0o600, b"cookie-data");
        append_file(b, "./.local/share/browser/cache2/junk", 0o644, b"cache-junk");
        append_file(b, "./.ssh/authorized_keys", 0o600, b"ssh-ed25519 host-only");
        append_file(b, "./.bashrc", 0o4644, b"export FOO=1\n");
        append_symlink(b, "./cur", ".bashrc");
        append_symlink(b, "./bad", "/etc/passwd");
    });

    let staged = bundles
        .stage_live_user_data(&mut Cursor::new(raw_tar))
        .unwrap();
    assert_eq!(staged.uncompressed_bytes(), (b"cookie-data".len() + b"export FOO=1\n".len()) as u64);

    let manifest = BundleManifest {
        format_version: BUNDLE_USER_DATA_VERSION,
        exported_at_unix: 1_750_000_000,
        app_version: "0.4.3".into(),
        profile_name: "Cross OS".into(),
        resources: Resources::default(),
        exit_kind: "system".into(),
        exit_endpoint: None,
        modules: vec!["browser".into()],
        includes_secrets: false,
        secret_count: 0,
        includes_disk: false,
        disk_logical_bytes: 0,
        disk_allocated_bytes: 0,
        disk_arch: None,
        includes_user_data: true,
        user_data_bytes: staged.uncompressed_bytes(),
    };
    let bundle_path = dir.path().join("cross.anclav");
    bundles
        .write_bundle(WriteBundleRequest {
            profile_id: &src_id,
            out_path: &bundle_path,
            passphrase: "portable-passphrase",
            manifest: &manifest,
            profile: &sample_portable(),
            secrets: None,
            include_disk: false,
            user_data_path: staged.path(),
        })
        .unwrap();
    drop(staged);

    let unpacked = bundles
        .unpack_bundle(&bundle_path, "portable-passphrase", 0)
        .unwrap();
    assert!(unpacked.disk.is_none());
    assert!(unpacked.manifest.includes_user_data);
    bundles
        .commit_user_data(&dst_id, unpacked.user_data.unwrap())
        .unwrap();
    let pending_path = layout.profile(&dst_id).join(PENDING_USER_DATA_FILE);
    assert!(pending_path.is_file());

    // First restore attempt fails: pending archive stays for retry.
    let err = bundles.apply_pending_user_data(&dst_id, &mut |_| Err("vm stopped".into()));
    assert!(err.is_err());
    assert!(pending_path.is_file());

    // Second restore attempt succeeds: inspect restored tar contents, file is removed.
    let mut captured = Vec::new();
    let applied = bundles
        .apply_pending_user_data(&dst_id, &mut |r| {
            r.read_to_end(&mut captured)?;
            Ok(())
        })
        .unwrap();
    assert!(applied);
    assert!(!pending_path.exists());

    // Third call is a fast no-op.
    assert!(!bundles.apply_pending_user_data(&dst_id, &mut |_| Ok(())).unwrap());

    let mut archive = Archive::new(GzDecoder::new(Cursor::new(captured)));
    let names: Vec<String> = archive
        .entries()
        .unwrap()
        .map(|e| e.unwrap().path().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec![".local/share/browser/cookies.sqlite", ".bashrc", "cur"]);
}

#[test]
fn full_disk_with_mismatched_arch_is_rejected_before_unpacking() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let bundles = FsBundles::with_kdf(layout.clone(), FAST_KDF);
    let src_id = ProfileId::try_from("arch-src").unwrap();
    fs::create_dir_all(layout.profile(&src_id)).unwrap();
    fs::write(layout.profile(&src_id).join("disk.raw"), vec![0xAB; 4096]).unwrap();
    let foreign_arch = if std::env::consts::ARCH == "aarch64" {
        "x86_64"
    } else {
        "aarch64"
    };
    let manifest = BundleManifest {
        format_version: BUNDLE_FORMAT_VERSION,
        exported_at_unix: 1_750_000_000,
        app_version: "0.4.3".into(),
        profile_name: "Arch Box".into(),
        resources: Resources::default(),
        exit_kind: "system".into(),
        exit_endpoint: None,
        modules: Vec::new(),
        includes_secrets: false,
        secret_count: 0,
        includes_disk: true,
        disk_logical_bytes: 4096,
        disk_allocated_bytes: 4096,
        disk_arch: Some(foreign_arch.into()),
        includes_user_data: false,
        user_data_bytes: 0,
    };
    let path = dir.path().join("foreign.anclav");
    bundles
        .write_bundle(WriteBundleRequest {
            profile_id: &src_id,
            out_path: &path,
            passphrase: "arch-passphrase",
            manifest: &manifest,
            profile: &sample_portable(),
            secrets: None,
            include_disk: true,
            user_data_path: None,
        })
        .unwrap();

    // Inspect still succeeds so UI can show the mismatch clearly.
    let inspected = bundles.inspect_bundle(&path, "arch-passphrase").unwrap();
    assert_eq!(inspected.disk_arch.as_deref(), Some(foreign_arch));

    // Unpack fails fast with DiskArchMismatch.
    let err = bundles.unpack_bundle(&path, "arch-passphrase", 1024 * 1024).unwrap_err();
    assert!(matches!(
        err.downcast_ref::<BundleError>(),
        Some(BundleError::DiskArchMismatch { source_arch, target_arch })
            if source_arch == foreign_arch && target_arch == std::env::consts::ARCH
    ));
}

#[test]
fn offline_ext4_reader_exports_gpt_home_and_skips_caches_when_mkfs_ext4_is_present() {
    use std::io::{Seek, SeekFrom, Write};
    use std::process::Command;

    let Some(mkfs) = ["/sbin/mkfs.ext4", "/usr/sbin/mkfs.ext4", "mkfs.ext4"]
        .into_iter()
        .find(|bin| Command::new(bin).arg("-V").output().is_ok_and(|o| o.status.success()))
    else {
        return;
    };

    let dir = tempfile::tempdir().unwrap();
    let root_tree = dir.path().join("tree");
    let home = root_tree.join("home/dev");
    fs::create_dir_all(home.join(".local/share/browser/cache2")).unwrap();
    fs::create_dir_all(home.join(".ssh")).unwrap();
    fs::create_dir_all(home.join(".cache")).unwrap();
    fs::write(home.join(".local/share/browser/cookies.sqlite"), b"real-cookies").unwrap();
    fs::write(home.join(".local/share/browser/cache2/skip.bin"), b"junk").unwrap();
    fs::write(home.join(".ssh/authorized_keys"), b"host-key").unwrap();
    fs::write(home.join(".ssh/id_ed25519"), b"user-key").unwrap();
    fs::write(home.join(".cache/tmp"), b"cache").unwrap();
    std::os::unix::fs::symlink(".local/share/browser/cookies.sqlite", home.join("cur")).unwrap();
    std::os::unix::fs::symlink("cur", home.join("a_chain_before")).unwrap();
    std::os::unix::fs::symlink("cur", home.join("z_chain_after")).unwrap();
    std::os::unix::fs::symlink("id_ed25519", home.join(".ssh/default_key")).unwrap();
    std::os::unix::fs::symlink("/etc/passwd", home.join("bad_link")).unwrap();

    // Build a small 4 MiB ext4 filesystem populated with `-d` (requires zero root!).
    let ext4_img = dir.path().join("part.ext4");
    File::create(&ext4_img).unwrap().set_len(4 * 1024 * 1024).unwrap();
    let status = Command::new(mkfs)
        .args(["-q", "-F", "-O", "metadata_csum_seed", "-d"])
        .arg(&root_tree)
        .arg(&ext4_img)
        .status()
        .unwrap();
    assert!(status.success(), "mkfs.ext4 -d failed");

    // Wrap the ext4 partition inside a minimal valid GPT disk image starting at LBA 2048.
    let layout = Layout::new(dir.path().join("data"));
    let pid = ProfileId::try_from("ext4-box").unwrap();
    fs::create_dir_all(layout.profile(&pid)).unwrap();
    let disk_path = layout.profile(&pid).join("disk.raw");
    let part_start_lba: u64 = 2048;
    let part_sectors: u64 = (4 * 1024 * 1024) / 512;
    let mut disk = File::create(&disk_path).unwrap();
    disk.set_len((part_start_lba + part_sectors + 64) * 512).unwrap();
    let mut hdr = [0u8; 92];
    hdr[0..8].copy_from_slice(b"EFI PART");
    hdr[72..80].copy_from_slice(&2u64.to_le_bytes());
    disk.seek(SeekFrom::Start(512)).unwrap();
    disk.write_all(&hdr).unwrap();
    let mut entry = [0u8; 128];
    entry[32..40].copy_from_slice(&part_start_lba.to_le_bytes());
    entry[40..48].copy_from_slice(&(part_start_lba + part_sectors - 1).to_le_bytes());
    disk.seek(SeekFrom::Start(2 * 512)).unwrap();
    disk.write_all(&entry).unwrap();
    disk.seek(SeekFrom::Start(part_start_lba * 512)).unwrap();
    std::io::copy(&mut File::open(&ext4_img).unwrap(), &mut disk).unwrap();
    disk.sync_all().unwrap();

    let bundles = FsBundles::with_kdf(layout, FAST_KDF);
    let staged = bundles.export_offline_user_data(&pid, "dev").unwrap();
    let mut file = File::open(staged.path().unwrap()).unwrap();
    let mut archive = Archive::new(GzDecoder::new(&mut file));
    let mut names = Vec::new();
    let mut cookies_mtime = 0u64;
    for entry in archive.entries().unwrap() {
        let e = entry.unwrap();
        let name = e.path().unwrap().to_string_lossy().into_owned();
        if name == ".local/share/browser/cookies.sqlite" {
            cookies_mtime = e.header().mtime().unwrap_or(0);
        }
        names.push(name);
    }
    names.sort();
    assert!(names.contains(&".local/share/browser/cookies.sqlite".to_owned()));
    assert!(cookies_mtime > 0, "ext4 mtime must be preserved");
    assert!(names.contains(&".ssh/id_ed25519".to_owned()));
    assert!(names.contains(&"cur".to_owned()));
    assert!(!names.iter().any(|n| n.contains("a_chain_before") || n.contains("z_chain_after")));
    assert!(!names.iter().any(|n| n.contains("cache2") || n.contains(".cache")));
    assert!(!names.iter().any(|n| n.contains("authorized_keys") || n.contains("bad_link") || n.contains("default_key")));
}
