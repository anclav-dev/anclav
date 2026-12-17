use std::fs;

use anclav_app::{AppError, ImageCatalog, ImageUpdate, ReleaseRefusal};
use anclav_release::test_server::TestServer;
use anclav_release::{
    Artifact, FORMAT, Packing, RELEASE_FILE, Release, SIGNATURE_FILE, SigningKey, sha256_hex,
};
use anclav_store_fs::{FsImages, Layout};

use super::*;

const BUILT_AT: &str = "2026-12-10T07:15:38Z";
const PROTOCOL: u32 = 7;

/// A build folder as image/builder leaves it.
fn build() -> Vec<(&'static str, Vec<u8>)> {
    let manifest = serde_json::json!({
        "os": "Debian", "kernel_release": "6.12.0", "kernel_format": "raw", "root_partition": 1,
        "base_fs_uuid": "u1", "base_part_uuid": "u2", "built_at": BUILT_AT, "packages": 1,
        "guest_protocol": PROTOCOL,
    });
    let mut disk = vec![0u8; 1 << 20];
    disk[..512].fill(7);
    vec![
        ("manifest.json", serde_json::to_vec(&manifest).unwrap()),
        ("rootfs.raw", disk),
        ("vmlinuz", b"kernel".to_vec()),
        ("initrd.img", b"initrd".to_vec()),
        ("system.img", b"system".to_vec()),
    ]
}

/// The build released at a loopback address, signed by `key`.
fn publish(key: &SigningKey, files: &[(&str, Vec<u8>)]) -> TestServer {
    let image = anclav_domain::image_id(BUILT_AT);
    let release = Release {
        format: FORMAT,
        image: image.clone(),
        guest_protocol: PROTOCOL,
        arch: Some(std::env::consts::ARCH.into()),
        artifacts: files
            .iter()
            .map(|(name, bytes)| Artifact {
                name: (*name).into(),
                version: image.clone(),
                bytes: bytes.len() as u64,
                sha256: sha256_hex(bytes),
                packing: Packing::None,
                unpacked: None,
            })
            .collect(),
    };
    let bytes = release.to_bytes().unwrap();
    let latest = if cfg!(target_arch = "x86_64") {
        "latest-x86_64"
    } else {
        "latest"
    };
    let mut served = vec![
        (latest.to_owned(), image.clone().into_bytes()),
        (format!("{image}/{SIGNATURE_FILE}"), key.sign(&bytes).into_bytes()),
        (format!("{image}/{RELEASE_FILE}"), bytes),
    ];
    served.extend(files.iter().map(|(n, b)| (format!("{image}/{n}"), b.clone())));
    let refs: Vec<(&str, &[u8])> = served.iter().map(|(p, b)| (p.as_str(), b.as_slice())).collect();
    TestServer::start(&refs)
}

#[test]
fn a_published_image_is_downloaded_checked_and_imported_as_a_built_one() {
    let (key, _) = SigningKey::generate().unwrap();
    let files = build();
    let server = publish(&key, &files);
    let home = tempfile::tempdir().unwrap();
    let layout = Layout::new(home.path());
    let images = FsImages::new(layout.clone());
    let built_in = BuiltIn::new(&server.base, &key.public_key(), None);
    let source = ReleaseSource::new(None, None, &built_in, &layout.image_downloads())
        .unwrap()
        .unwrap();
    let update = ImageUpdate {
        releases: Some(&source),
        images: &images,
        guest_protocol: PROTOCOL,
    };
    let offer = update.check().unwrap().expect("offered on a first run");
    let installed = update
        .install(&offer, &mut |_| {}, &AtomicBool::new(false))
        .unwrap();
    let id = installed.id;
    assert_eq!(installed.leftover, None);
    assert_eq!(id, anclav_domain::image_id(BUILT_AT));
    let current = images.current().unwrap().unwrap();
    assert_eq!(current.id, id);
    assert!(current.fits(PROTOCOL));
    assert_eq!(fs::read(&current.rootfs).unwrap(), files[1].1);
    assert_eq!(fs::read(&current.kernel).unwrap(), b"kernel");
    assert!(!layout.image_downloads().exists(), "the downloaded copy went");
    assert_eq!(update.check().unwrap(), None, "up to date now");
}

#[test]
fn without_an_address_or_a_key_there_is_nothing_to_fetch() {
    let (key, _) = SigningKey::generate().unwrap();
    let root = tempfile::tempdir().unwrap();
    let none = BuiltIn::parse("{}").unwrap();
    assert!(
        ReleaseSource::new(None, None, &none, root.path())
            .unwrap()
            .is_none()
    );
    let no_url = BuiltIn::new("", &key.public_key(), None);
    assert!(
        ReleaseSource::new(None, None, &no_url, root.path())
            .unwrap()
            .is_none()
    );
    let set = ReleaseSource::new(Some("https://mirror.example"), None, &no_url, root.path());
    assert!(
        set.unwrap().is_some(),
        "the person's address with the built-in key"
    );
}

#[test]
fn a_mismatched_manifest_in_a_release_leaves_current_and_stored_images_untouched() {
    let (key, _) = SigningKey::generate().unwrap();
    let home = tempfile::tempdir().unwrap();
    let layout = Layout::new(home.path());
    let images = FsImages::new(layout.clone());

    // Install an existing image first.
    let existing_built_at = "2026-12-08T09:41:19Z";
    let existing_build = tempfile::tempdir().unwrap();
    for (name, bytes) in build() {
        let bytes = if name == "manifest.json" {
            serde_json::to_vec(&serde_json::json!({
                "os": "Debian", "kernel_release": "6.12.0", "kernel_format": "raw", "root_partition": 1,
                "base_fs_uuid": "u1", "base_part_uuid": "u2", "built_at": existing_built_at, "packages": 1,
                "guest_protocol": PROTOCOL,
            }))
            .unwrap()
        } else if name == "vmlinuz" {
            b"original-kernel".to_vec()
        } else {
            bytes
        };
        fs::write(existing_build.path().join(name), bytes).unwrap();
    }
    let existing_id = images.import(existing_build.path()).unwrap();

    // Publish a release claiming BUILT_AT (newer), whose manifest.json names existing_built_at!
    let mut bad_files = build();
    bad_files[0].1 = serde_json::to_vec(&serde_json::json!({
        "os": "Debian", "kernel_release": "6.12.0", "kernel_format": "raw", "root_partition": 1,
        "base_fs_uuid": "u1", "base_part_uuid": "u2", "built_at": existing_built_at, "packages": 1,
        "guest_protocol": PROTOCOL,
    }))
    .unwrap();
    bad_files[2].1 = b"tampered-kernel".to_vec();
    let server = publish(&key, &bad_files);
    let built_in = BuiltIn::new(&server.base, &key.public_key(), None);
    let source = ReleaseSource::new(None, None, &built_in, &layout.image_downloads())
        .unwrap()
        .unwrap();
    let update = ImageUpdate {
        releases: Some(&source),
        images: &images,
        guest_protocol: PROTOCOL,
    };
    let offer = update.check().unwrap().expect("offered");
    let err = update
        .install(&offer, &mut |_| {}, &AtomicBool::new(false))
        .unwrap_err();
    assert!(
        matches!(err, AppError::Release(ReleaseRefusal::Untrusted)),
        "{err}"
    );
    let current = images.current().unwrap().unwrap();
    assert_eq!(current.id, existing_id);
    assert_eq!(fs::read(&current.kernel).unwrap(), b"original-kernel");
    assert!(!layout.images().join(&offer.image).exists());
    assert!(
        !layout.image_downloads().exists(),
        "bad staging files are cleared on Untrusted"
    );
}
