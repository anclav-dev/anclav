use std::os::unix::fs::symlink;
use std::time::{Duration, Instant};

use anclav_domain::{AddonAnswer, AddonId, BROWSER_ADDONS_DIR, sha256_hex};

use super::{
    ADDON_REMOVE_ARG, ADDON_STAGE_DIR, ADDON_UNPACK_ARG, AddonTransfers, TRANSFER_IDLE_TTL, remove_as_user,
    unpack_as_user,
};

fn make_stored_zip(files: &[(&str, &[u8], u32)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut cd = Vec::new();
    for &(name, data, mode) in files {
        let offset = u32::try_from(out.len()).unwrap();
        let crc = simple_crc32(data);
        let nb = name.as_bytes();
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&u32::try_from(data.len()).unwrap().to_le_bytes());
        out.extend_from_slice(&u32::try_from(data.len()).unwrap().to_le_bytes());
        out.extend_from_slice(&u16::try_from(nb.len()).unwrap().to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(nb);
        out.extend_from_slice(data);
        cd.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        cd.extend_from_slice(&[20, 3]);
        cd.extend_from_slice(&20u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u32.to_le_bytes());
        cd.extend_from_slice(&crc.to_le_bytes());
        cd.extend_from_slice(&u32::try_from(data.len()).unwrap().to_le_bytes());
        cd.extend_from_slice(&u32::try_from(data.len()).unwrap().to_le_bytes());
        cd.extend_from_slice(&u16::try_from(nb.len()).unwrap().to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&(mode << 16).to_le_bytes());
        cd.extend_from_slice(&offset.to_le_bytes());
        cd.extend_from_slice(nb);
    }
    let cd_off = u32::try_from(out.len()).unwrap();
    let cd_len = u32::try_from(cd.len()).unwrap();
    out.extend_from_slice(&cd);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    let n = u16::try_from(files.len()).unwrap();
    out.extend_from_slice(&n.to_le_bytes());
    out.extend_from_slice(&n.to_le_bytes());
    out.extend_from_slice(&cd_len.to_le_bytes());
    out.extend_from_slice(&cd_off.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

fn simple_crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

#[test]
fn stages_verifies_from_open_fd_unpacks_and_removes_cleanly() {
    let stage = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let zip = make_stored_zip(&[
        ("manifest.json", br#"{"name":"Demo","version":"1.0"}"#, 0o100_644),
        ("src/main.js", b"alert(1);", 0o100_644),
    ]);
    let sha = sha256_hex(&zip);
    let id = AddonId::try_from("demo-ext").unwrap();
    let store = AddonTransfers::in_dir(stage.path().join("stage"));
    let now = Instant::now();
    let AddonAnswer::Transfer { transfer } = store.begin(id.clone(), zip.len() as u64, sha, now).unwrap()
    else {
        unreachable!("expected transfer");
    };
    for part in zip.chunks(64) {
        store.chunk(transfer, part, now).unwrap();
    }
    let (verified_id, bytes) = store.take_verified(transfer).unwrap();
    assert_eq!(verified_id, id);
    unpack_as_user(home.path(), &verified_id, &bytes).unwrap();
    let dir = home.path().join(BROWSER_ADDONS_DIR).join("demo-ext");
    assert_eq!(std::fs::read(dir.join("src/main.js")).unwrap(), b"alert(1);");

    remove_as_user(home.path(), &id).unwrap();
    assert!(!dir.exists());

    for name in [ADDON_STAGE_DIR, ADDON_UNPACK_ARG, ADDON_REMOVE_ARG] {
        let lower = name.to_lowercase();
        assert!(!lower.contains("anclav") && !lower.contains("enclave"));
    }
}

#[test]
fn dangling_symlinks_are_replaced_and_zipslip_leaves_no_files() {
    let home = tempfile::tempdir().unwrap();
    let base = home.path().join(BROWSER_ADDONS_DIR);
    std::fs::create_dir_all(&base).unwrap();
    symlink("/nonexistent-target-1", base.join(".unpack-demo-ext")).unwrap();
    symlink("/nonexistent-target-2", base.join("demo-ext")).unwrap();

    let zip = make_stored_zip(&[("manifest.json", br#"{"name":"Demo","version":"1.0"}"#, 0o100_644)]);
    let id = AddonId::try_from("demo-ext").unwrap();
    unpack_as_user(home.path(), &id, &zip).unwrap();
    assert!(base.join("demo-ext/manifest.json").is_file());

    let evil = make_stored_zip(&[
        ("manifest.json", br#"{"name":"Evil","version":"1.0"}"#, 0o100_644),
        ("../outside.txt", b"pwn", 0o100_644),
    ]);
    let evil_id = AddonId::try_from("evil-ext").unwrap();
    assert!(unpack_as_user(home.path(), &evil_id, &evil).is_err());
    assert!(!base.join("evil-ext").exists());
    assert!(!base.join("outside.txt").exists());
}

#[test]
fn idle_transfers_expire_and_free_inflight_slots() {
    let stage = tempfile::tempdir().unwrap();
    let store = AddonTransfers::in_dir(stage.path().join("stage"));
    let start = Instant::now();
    let id = AddonId::try_from("demo-ext").unwrap();
    let sha = "a".repeat(64);
    for _ in 0..4 {
        store.begin(id.clone(), 16, sha.clone(), start).unwrap();
    }
    assert!(store.begin(id.clone(), 16, sha.clone(), start).is_err());
    let later = start + TRANSFER_IDLE_TTL + Duration::from_secs(1);
    store.begin(id, 16, sha, later).unwrap();
}
