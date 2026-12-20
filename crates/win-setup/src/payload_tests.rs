use std::io::Cursor;

use super::*;

fn fake_pe64_stub() -> Vec<u8> {
    let mut buf = vec![0u8; 512];
    buf[0..2].copy_from_slice(b"MZ");
    buf[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
    buf[0x80..0x84].copy_from_slice(b"PE\0\0");
    buf[0x80 + 20..0x80 + 22].copy_from_slice(&240u16.to_le_bytes());
    buf[0x80 + 24..0x80 + 26].copy_from_slice(&0x020Bu16.to_le_bytes());
    buf[0x80 + 24 + 108..0x80 + 24 + 112].copy_from_slice(&16u32.to_le_bytes());
    buf
}

#[test]
fn pack_verify_extract_unsigned_signed_and_tampered() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (stub, staging, packed) = (
        tmp.path().join("s.exe"),
        tmp.path().join("st"),
        tmp.path().join("p.exe"),
    );
    fs::write(&stub, fake_pe64_stub()).expect("stub");
    fs::create_dir_all(staging.join("sub")).expect("mkdir");
    fs::write(staging.join("anclav.exe"), b"cli-binary").expect("cli");
    fs::write(staging.join("sub/data.bin"), b"nested-payload-123").expect("nested");
    pack_installer(&stub, &staging, &packed).expect("pack");

    let out = tmp.path().join("installed");
    let mut stages = Vec::new();
    let files = verify_and_extract_from(&packed, &out, &mut |s, p, _| {
        stages.push((s.to_owned(), p));
    })
    .expect("unsigned");
    assert_eq!(files, vec!["anclav.exe", "sub/data.bin"]);
    assert_eq!(fs::read(out.join("sub/data.bin")).expect("read"), b"nested-payload-123");
    assert!(
        stages.iter().any(|(s, _)| s == "verifying")
            && stages.iter().any(|(s, _)| s == "extracting")
    );

    // Simulate Authenticode PE32+ signature with 5-byte alignment padding.
    let mut signed = fs::read(&packed).expect("read");
    signed.extend_from_slice(&[0u8; 5]);
    let cert_off = u32::try_from(signed.len()).expect("cert_off");
    signed.extend_from_slice(&[0x30u8; 128]);
    let sec = 0x80 + 24 + 144;
    signed[sec..sec + 4].copy_from_slice(&cert_off.to_le_bytes());
    signed[sec + 4..sec + 8].copy_from_slice(&128u32.to_le_bytes());
    let signed_path = tmp.path().join("signed.exe");
    fs::write(&signed_path, &signed).expect("signed");
    assert_eq!(
        verify_and_extract_from(&signed_path, &tmp.path().join("out2"), &mut |_, _, _| {})
            .expect("signed"),
        files
    );

    let mut tampered = fs::read(&packed).expect("read");
    tampered[520] ^= 0xFF;
    let bad_path = tmp.path().join("tampered.exe");
    fs::write(&bad_path, &tampered).expect("tampered");
    let err = verify_and_extract_from(&bad_path, &tmp.path().join("bad"), &mut |_, _, _| {})
        .expect_err("tamper");
    assert!(err.contains("SHA-256"), "unexpected error: {err}");
}

#[test]
fn rejects_oversized_uncompressed_len_in_footer() {
    let mut buf = vec![0u8; 128];
    let oversized = PayloadMeta {
        payload_offset: 64,
        payload_len: 64,
        uncompressed_len: MAX_UNCOMPRESSED_BYTES + 1,
        sha256: [0xAB; 32],
    };
    buf.extend_from_slice(&encode_footer(oversized));
    let total_len = u64::try_from(buf.len()).expect("len");
    let mut cursor = Cursor::new(&buf);
    assert!(
        find_payload_footer(&mut cursor, total_len).is_none(),
        "footer with uncompressed_len > MAX_UNCOMPRESSED_BYTES must be rejected"
    );

    // Exact boundary MAX_UNCOMPRESSED_BYTES is accepted by footer parser.
    let mut buf_ok = vec![0u8; 128];
    let at_limit = PayloadMeta {
        payload_offset: 64,
        payload_len: 64,
        uncompressed_len: MAX_UNCOMPRESSED_BYTES,
        sha256: [0xCD; 32],
    };
    buf_ok.extend_from_slice(&encode_footer(at_limit));
    let ok_len = u64::try_from(buf_ok.len()).expect("len");
    let mut cursor_ok = Cursor::new(&buf_ok);
    assert_eq!(find_payload_footer(&mut cursor_ok, ok_len), Some(at_limit));
}

#[test]
fn rejects_path_traversal_and_unsafe_relative_paths() {
    for bad in [
        "", "/etc/passwd", "../evil.exe", "a/../b.exe", r"a\b.exe", r"C:\abs.exe",
        "foo:ads", "dir/CON.txt", "dir/NUL .bin", "dir/COM1", "trailing.", "trailing ", "bad\nname",
    ] {
        assert!(validate_rel_path(bad).is_err(), "must reject {bad:?}");
    }
    assert!(validate_rel_path("anclav-desktop.exe").is_ok());
    assert!(validate_rel_path("assets/icons/app.ico").is_ok());
}

#[test]
fn create_unique_temp_beside_generates_distinct_paths() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dest = tmp.path().join("anclav.exe");
    let (p1, f1) = create_unique_temp_beside(&dest).expect("tmp1");
    let (p2, f2) = create_unique_temp_beside(&dest).expect("tmp2");
    drop((f1, f2));
    assert_ne!(p1, p2);
    assert!(p1.is_file() && p2.is_file());
}
