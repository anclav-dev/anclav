use std::io::Write;

use flate2::Compression;
use flate2::write::DeflateEncoder;

use super::zip::{CD_SIG, EOCD_SIG, LFH_SIG, MAX_CD_BYTES, METHOD_DEFLATE, METHOD_STORED};
use super::*;
use crate::browser_plan::{
    FONTS_VOLUME_ID, LEGACY_FONTS_VOLUME_ID, LEGACY_OVERRIDE_VOLUME_ID, OVERRIDE_VOLUME_ID,
    is_fonts_volume_id, is_override_volume_id,
};

fn make_fake_iso_with_vol_id(vol_id: &str) -> Vec<u8> {
    let pvd_at = usize::try_from(ISO_PVD_AT).unwrap();
    let mut img = vec![0u8; pvd_at + 2048];
    let pvd = &mut img[pvd_at..];
    pvd[..7].copy_from_slice(ISO_PVD_HEADER);
    pvd[40..72].fill(b' ');
    pvd[40..40 + vol_id.len()].copy_from_slice(vol_id.as_bytes());
    img
}

/// Builds a minimal valid ZIP archive with `(name, bytes, deflate, unix_mode)`.
fn make_zip(files: &[(&str, &[u8], bool, u32)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut cd = Vec::new();
    for &(name, data, deflate, unix_mode) in files {
        let local_offset = u32::try_from(out.len()).unwrap();
        let crc = crc32fast::hash(data);
        let (method, payload) = if deflate {
            let mut enc = DeflateEncoder::new(Vec::new(), Compression::fast());
            enc.write_all(data).unwrap();
            (METHOD_DEFLATE, enc.finish().unwrap())
        } else {
            (METHOD_STORED, data.to_vec())
        };
        let comp_len = u32::try_from(payload.len()).unwrap();
        let uncomp_len = u32::try_from(data.len()).unwrap();
        let name_len = u16::try_from(name.len()).unwrap();

        out.extend_from_slice(&LFH_SIG.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&comp_len.to_le_bytes());
        out.extend_from_slice(&uncomp_len.to_le_bytes());
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&payload);

        cd.extend_from_slice(&CD_SIG.to_le_bytes());
        cd.extend_from_slice(&((3u16 << 8) | 20).to_le_bytes());
        cd.extend_from_slice(&20u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&method.to_le_bytes());
        cd.extend_from_slice(&0u32.to_le_bytes());
        cd.extend_from_slice(&crc.to_le_bytes());
        cd.extend_from_slice(&comp_len.to_le_bytes());
        cd.extend_from_slice(&uncomp_len.to_le_bytes());
        cd.extend_from_slice(&name_len.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&(unix_mode << 16).to_le_bytes());
        cd.extend_from_slice(&local_offset.to_le_bytes());
        cd.extend_from_slice(name.as_bytes());
    }
    let cd_offset = u32::try_from(out.len()).unwrap();
    let cd_size = u32::try_from(cd.len()).unwrap();
    out.extend_from_slice(&cd);
    out.extend_from_slice(&EOCD_SIG.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    let count = u16::try_from(files.len()).unwrap();
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

#[test]
fn probes_iso_volume_id_distinguishing_fonts_and_override_neutral_and_legacy() {
    let dir = tempfile::tempdir().unwrap();
    let fonts_iso = dir.path().join("fonts.iso");
    let legacy_fonts_iso = dir.path().join("legacy-fonts.iso");
    let override_iso = dir.path().join("override.iso");
    let legacy_override_iso = dir.path().join("legacy-override.iso");
    let junk = dir.path().join("junk.bin");
    fs::write(&fonts_iso, make_fake_iso_with_vol_id(FONTS_VOLUME_ID)).unwrap();
    fs::write(&legacy_fonts_iso, make_fake_iso_with_vol_id(LEGACY_FONTS_VOLUME_ID)).unwrap();
    fs::write(&override_iso, make_fake_iso_with_vol_id(OVERRIDE_VOLUME_ID)).unwrap();
    fs::write(
        &legacy_override_iso,
        make_fake_iso_with_vol_id(LEGACY_OVERRIDE_VOLUME_ID),
    )
    .unwrap();
    fs::write(&junk, b"hsqs-not-an-iso").unwrap();

    let fonts_id = probe_iso_volume_id(&fonts_iso).unwrap();
    let legacy_fonts_id = probe_iso_volume_id(&legacy_fonts_iso).unwrap();
    let override_id = probe_iso_volume_id(&override_iso).unwrap();
    let legacy_override_id = probe_iso_volume_id(&legacy_override_iso).unwrap();

    assert_eq!(fonts_id, "MEDIA0");
    assert_eq!(legacy_fonts_id, "FONTS");
    assert_eq!(override_id, "MEDIA1");
    assert_eq!(legacy_override_id, "CAMOUFOX");
    assert!(is_fonts_volume_id(&fonts_id) && is_fonts_volume_id(&legacy_fonts_id));
    assert!(!is_fonts_volume_id(&override_id) && !is_fonts_volume_id("OTHER"));
    assert!(is_override_volume_id(&override_id) && is_override_volume_id(&legacy_override_id));
    assert!(!is_override_volume_id(&fonts_id) && !is_override_volume_id("OTHER"));
    assert_eq!(probe_iso_volume_id(&junk), None);
}

#[test]
fn extracts_override_zip_drops_other_os_fonts_preserves_exec_and_prunes_old_cache() {
    let dir = tempfile::tempdir().unwrap();
    let iso_mount = dir.path().join("iso");
    let cache = dir.path().join("cache");
    fs::create_dir_all(&iso_mount).unwrap();
    fs::create_dir_all(cache.join("stale-old-sha")).unwrap();
    fs::write(cache.join("stale-old-sha/camoufox"), b"old").unwrap();

    let sha = "b".repeat(64);
    fs::write(iso_mount.join("VERSION.TXT"), format!("v159.0-beta.44\n{sha}\n")).unwrap();
    let zip = make_zip(&[
        ("camoufox", b"#!/bin/sh\necho ok\n", true, 0o100_644),
        ("camoufox-bin", b"\x7fELFbin", false, 0o100_755),
        ("fonts/L/linux.ttf", b"linux-font", true, 0o100_644),
        ("fonts/M/mac.ttf", b"mac-font", true, 0o100_644),
        ("fonts/MW/macwin.ttf", b"mw-font", true, 0o100_644),
        ("fonts/W/win.ttf", b"win-font", true, 0o100_644),
        ("lib/libfoo.so.1", b"so-bytes", false, 0o100_644),
        ("lib/libfoo.so", b"libfoo.so.1", false, 0o120_777),
    ]);
    fs::write(iso_mount.join("CAMOUFOX.ZIP"), &zip).unwrap();

    let ready = ensure_cached_override(&iso_mount, &cache).unwrap();
    assert_eq!(ready, cache.join(&sha));
    assert!(ready.join("camoufox").is_file());
    assert_eq!(
        fs::metadata(ready.join("camoufox")).unwrap().permissions().mode() & 0o111,
        0o111
    );
    assert_eq!(
        fs::metadata(ready.join("camoufox-bin"))
            .unwrap()
            .permissions()
            .mode()
            & 0o111,
        0o111
    );
    assert!(ready.join("fonts/L/linux.ttf").is_file());
    assert!(!ready.join("fonts/M").exists());
    assert!(!ready.join("fonts/MW").exists());
    assert!(!ready.join("fonts/W").exists());
    assert!(
        ready
            .join("lib/libfoo.so")
            .symlink_metadata()
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(
        !cache.join("stale-old-sha").exists(),
        "old cached override dir is pruned"
    );
}

#[test]
fn rejects_zipslip_absolute_paths_and_escaping_symlinks() {
    let dir = tempfile::tempdir().unwrap();
    let cases = [
        ("zipslip", make_zip(&[("../escape", b"bad", false, 0o100_644)])),
        ("abs", make_zip(&[("/etc/passwd", b"bad", false, 0o100_644)])),
        (
            "escaping-symlink",
            make_zip(&[
                ("camoufox", b"ok", false, 0o100_755),
                ("sub/escape", b"../../etc/shadow", false, 0o120_777),
            ]),
        ),
        (
            "abs-symlink",
            make_zip(&[
                ("camoufox", b"ok", false, 0o100_755),
                ("escape", b"/etc/shadow", false, 0o120_777),
            ]),
        ),
        (
            "mid-path-dotdot-symlink",
            make_zip(&[
                ("camoufox", b"ok", false, 0o100_755),
                ("a/hop", b"sub/../../etc/shadow", false, 0o120_777),
            ]),
        ),
        (
            "chained-symlink-escape",
            make_zip(&[
                ("camoufox", b"ok", false, 0o100_755),
                ("sub/up", b"..", false, 0o120_777),
                ("a/chain", b"../sub/up/..", false, 0o120_777),
            ]),
        ),
        (
            "symlink-cycle",
            make_zip(&[
                ("camoufox", b"ok", false, 0o100_755),
                ("a", b"b", false, 0o120_777),
                ("b", b"a", false, 0o120_777),
            ]),
        ),
    ];
    for (name, bytes) in cases {
        let zip_path = dir.path().join(format!("{name}.zip"));
        let out_dir = dir.path().join(format!("out-{name}"));
        fs::write(&zip_path, &bytes).unwrap();
        fs::create_dir_all(&out_dir).unwrap();
        assert!(
            extract_override_zip(&zip_path, &out_dir).is_err(),
            "{name} must be rejected"
        );
    }

    // Directly verify post-extraction chained symlink escape even when symlinks
    // are already present on disk without mid-path `..`.
    let chain_root = dir.path().join("chain-root");
    fs::create_dir_all(chain_root.join("a/b")).unwrap();
    std::os::unix::fs::symlink("../..", chain_root.join("a/b/up")).unwrap();
    std::os::unix::fs::symlink("a/b/up/..", chain_root.join("escape")).unwrap();
    assert!(
        verify_symlink_stays_inside(&chain_root, "escape").is_err(),
        "chained symlink escaping root must be rejected"
    );
}

#[test]
fn rejects_oversized_central_directory_before_allocation() {
    let dir = tempfile::tempdir().unwrap();
    let mut eocd = Vec::new();
    eocd.extend_from_slice(&EOCD_SIG.to_le_bytes());
    eocd.extend_from_slice(&0u16.to_le_bytes());
    eocd.extend_from_slice(&0u16.to_le_bytes());
    eocd.extend_from_slice(&1u16.to_le_bytes());
    eocd.extend_from_slice(&1u16.to_le_bytes());
    let huge_cd = u32::try_from(MAX_CD_BYTES + 1).unwrap();
    eocd.extend_from_slice(&huge_cd.to_le_bytes());
    eocd.extend_from_slice(&0u32.to_le_bytes());
    eocd.extend_from_slice(&0u16.to_le_bytes());
    let zip_path = dir.path().join("huge-cd.zip");
    let out_dir = dir.path().join("out-huge-cd");
    fs::write(&zip_path, &eocd).unwrap();
    fs::create_dir_all(&out_dir).unwrap();
    let err = extract_override_zip(&zip_path, &out_dir).unwrap_err();
    assert!(
        err.to_string().contains("central directory exceeds size limit"),
        "unexpected error: {err:#}"
    );
}
