use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

use super::*;
use crate::crypto::{aes256_cbc_encrypt, aes256_gcm_encrypt, pbkdf2_hmac_sha256, sha1};

const OID_PBES2: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x05, 0x0d];
const OID_PBKDF2: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x05, 0x0c];
const OID_AES256_CBC: &[u8] = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x01, 0x2a];

enum CellVal<'a> {
    Null,
    Int(i64),
    Blob(&'a [u8]),
    Text(&'a str),
}

fn encode_varint(mut v: u64) -> Vec<u8> {
    if v == 0 {
        return vec![0];
    }
    let mut chunks = Vec::new();
    while v > 0 {
        chunks.push((v & 0x7f) as u8);
        v >>= 7;
    }
    chunks.reverse();
    let last = chunks.len() - 1;
    for byte in &mut chunks[..last] {
        *byte |= 0x80;
    }
    chunks
}

fn encode_record(vals: &[CellVal<'_>]) -> Vec<u8> {
    let mut serials = Vec::new();
    let mut body = Vec::new();
    for val in vals {
        match val {
            CellVal::Null => serials.push(0),
            CellVal::Int(0) => serials.push(8),
            CellVal::Int(1) => serials.push(9),
            CellVal::Int(n) => {
                serials.push(6);
                body.extend_from_slice(&n.to_be_bytes());
            }
            CellVal::Blob(b) => {
                serials.extend_from_slice(&encode_varint((b.len() as u64) * 2 + 12));
                body.extend_from_slice(b);
            }
            CellVal::Text(s) => {
                serials.extend_from_slice(&encode_varint((s.len() as u64) * 2 + 13));
                body.extend_from_slice(s.as_bytes());
            }
        }
    }
    let mut hdr_len_bytes = encode_varint((serials.len() + 1) as u64);
    let total_hdr = hdr_len_bytes.len() + serials.len();
    hdr_len_bytes = encode_varint(total_hdr as u64);
    assert_eq!(hdr_len_bytes.len() + serials.len(), total_hdr);
    let mut rec = Vec::with_capacity(total_hdr + body.len());
    rec.extend_from_slice(&hdr_len_bytes);
    rec.extend_from_slice(&serials);
    rec.extend_from_slice(&body);
    rec
}

fn write_leaf_page(page: &mut [u8], hdr_off: usize, records: &[Vec<u8>]) {
    page[hdr_off] = 0x0d; // table leaf
    let count = u16::try_from(records.len()).unwrap();
    page[hdr_off + 3..hdr_off + 5].copy_from_slice(&count.to_be_bytes());
    let mut content_end = page.len();
    for (idx, rec) in records.iter().enumerate() {
        let len_v = encode_varint(rec.len() as u64);
        let rowid_v = encode_varint((idx + 1) as u64);
        let cell_len = len_v.len() + rowid_v.len() + rec.len();
        content_end -= cell_len;
        let ptr_pos = hdr_off + 8 + idx * 2;
        let off_u16 = u16::try_from(content_end).unwrap();
        page[ptr_pos..ptr_pos + 2].copy_from_slice(&off_u16.to_be_bytes());
        let mut cur = content_end;
        page[cur..cur + len_v.len()].copy_from_slice(&len_v);
        cur += len_v.len();
        page[cur..cur + rowid_v.len()].copy_from_slice(&rowid_v);
        cur += rowid_v.len();
        page[cur..cur + rec.len()].copy_from_slice(rec);
    }
}

/// Builds a valid multi-table `SQLite3` database (page size 16384, one leaf page per table).
fn build_sqlite_db(tables: &[(&str, &str, Vec<Vec<u8>>)]) -> Vec<u8> {
    let page_size = 16_384usize;
    let total_pages = 1 + tables.len();
    let mut db = vec![0u8; page_size * total_pages];
    db[..16].copy_from_slice(b"SQLite format 3\0");
    let ps_u16 = u16::try_from(page_size).unwrap();
    db[16..18].copy_from_slice(&ps_u16.to_be_bytes());

    let mut master_records = Vec::new();
    for (idx, (name, sql, rows)) in tables.iter().enumerate() {
        let root_page = i64::try_from(idx + 2).unwrap();
        master_records.push(encode_record(&[
            CellVal::Text("table"),
            CellVal::Text(name),
            CellVal::Text(name),
            CellVal::Int(root_page),
            CellVal::Text(sql),
        ]));
        let start = (idx + 1) * page_size;
        write_leaf_page(&mut db[start..start + page_size], 0, rows);
    }
    write_leaf_page(&mut db[..page_size], 100, &master_records);
    db
}

fn der_tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    if content.len() < 128 {
        out.push(u8::try_from(content.len()).unwrap());
    } else {
        out.push(0x81);
        out.push(u8::try_from(content.len()).unwrap());
    }
    out.extend_from_slice(content);
    out
}

fn encode_nss_pbes2(global_salt: &[u8], primary_pw: &[u8], plaintext: &[u8]) -> Vec<u8> {
    let entry_salt = b"0123456789abcdef0123456789abcdef";
    let iterations = 1u32;
    let iv_14 = *b"1234567890abcd";
    let mut iv_16 = [0u8; 16];
    iv_16[0] = 0x04;
    iv_16[1] = 0x0e;
    iv_16[2..].copy_from_slice(&iv_14);

    let mut salt_and_pw = Vec::with_capacity(global_salt.len() + primary_pw.len());
    salt_and_pw.extend_from_slice(global_salt);
    salt_and_pw.extend_from_slice(primary_pw);
    let hp = sha1(&salt_and_pw);
    let mut key = [0u8; 32];
    pbkdf2_hmac_sha256(&hp, entry_salt, iterations, &mut key);
    let ct = aes256_cbc_encrypt(&key, &iv_16, plaintext);

    let kdf_params = der_tlv(
        0x30,
        &[
            der_tlv(0x04, entry_salt),
            der_tlv(0x02, &[1]),
            der_tlv(0x02, &[32]),
        ]
        .concat(),
    );
    let kdf_seq = der_tlv(0x30, &[der_tlv(0x06, OID_PBKDF2), kdf_params].concat());
    let enc_seq = der_tlv(
        0x30,
        &[der_tlv(0x06, OID_AES256_CBC), der_tlv(0x04, &iv_14)].concat(),
    );
    let pbes2_params = der_tlv(0x30, &[kdf_seq, enc_seq].concat());
    let alg_seq = der_tlv(0x30, &[der_tlv(0x06, OID_PBES2), pbes2_params].concat());
    der_tlv(0x30, &[alg_seq, der_tlv(0x04, &ct)].concat())
}

fn build_key4_db(as_key: &[u8; 32], primary_pw: &[u8], text_label: bool) -> Vec<u8> {
    let global_salt = b"global-salt-bytes-01";
    let item2 = encode_nss_pbes2(global_salt, primary_pw, b"password-check");
    let a11 = encode_nss_pbes2(global_salt, primary_pw, as_key);

    let meta_rows = vec![encode_record(&[
        CellVal::Text("password"),
        CellVal::Blob(global_salt),
        CellVal::Blob(&item2),
    ])];
    let label_cell = if text_label {
        CellVal::Text("as-logins-key")
    } else {
        CellVal::Blob(b"as-logins-key")
    };
    let priv_rows = vec![
        encode_record(&[CellVal::Int(1), CellVal::Null, CellVal::Blob(b"ignored")]),
        encode_record(&[CellVal::Int(2), label_cell, CellVal::Blob(&a11)]),
    ];
    build_sqlite_db(&[
        (
            "metaData",
            "CREATE TABLE metaData (id TEXT, item1 BLOB, item2 BLOB)",
            meta_rows,
        ),
        (
            "nssPrivate",
            "CREATE TABLE nssPrivate (id INTEGER PRIMARY KEY, a3 BLOB, a11 BLOB)",
            priv_rows,
        ),
    ])
}

fn make_jwe(key: &[u8; 32], iv: &[u8; 12], header_json: &str, plaintext_json: &str) -> String {
    let protected_b64 = URL_SAFE_NO_PAD.encode(header_json.as_bytes());
    let (ct, tag) = aes256_gcm_encrypt(key, iv, protected_b64.as_bytes(), plaintext_json.as_bytes());
    format!(
        "{protected_b64}..{}.{}.{}",
        URL_SAFE_NO_PAD.encode(iv),
        URL_SAFE_NO_PAD.encode(&ct),
        URL_SAFE_NO_PAD.encode(tag),
    )
}

fn row(guid: &str, origin: &str, ts: i64, flag: i64, sec: &str) -> Vec<u8> {
    encode_record(&[
        CellVal::Null,
        CellVal::Text(guid),
        CellVal::Text(origin),
        CellVal::Int(ts),
        CellVal::Int(flag),
        CellVal::Text(sec),
    ])
}

#[test]
fn decodes_logins_l_and_m_with_dedup_skip_flags_and_64bit_timestamps() {
    let as_key = [0x5au8; 32];
    let key4 = build_key4_db(&as_key, b"", false);

    let hdr = r#"{"alg":"dir","enc":"A256GCM"}"#;
    let jwe_local = make_jwe(&as_key, &[1u8; 12], hdr, r#"{"u":"alice","p":"local-pw"}"#);
    let jwe_deleted = make_jwe(&as_key, &[2u8; 12], hdr, r#"{"u":"gone","p":"deleted-pw"}"#);
    let jwe_shared_l = make_jwe(&as_key, &[3u8; 12], hdr, r#"{"u":"shared","p":"from-L"}"#);
    let jwe_shared_m = make_jwe(&as_key, &[4u8; 12], hdr, r#"{"u":"shared","p":"from-M"}"#);
    let jwe_overridden = make_jwe(&as_key, &[5u8; 12], hdr, r#"{"u":"old","p":"overridden"}"#);
    let jwe_mirror = make_jwe(&as_key, &[6u8; 12], hdr, r#"{"u":"bob","p":"mirror-pw"}"#);
    let jwe_tomb = make_jwe(&as_key, &[10u8; 12], hdr, r#"{"u":"zombie","p":"stale"}"#);
    let jwe_no_guid = make_jwe(&as_key, &[7u8; 12], hdr, r#"{"u":"anon","p":"fallback-id"}"#);
    let bad_tag_jwe = {
        let protected_b64 = URL_SAFE_NO_PAD.encode(hdr.as_bytes());
        let iv = [8u8; 12];
        let (ct, mut tag) = aes256_gcm_encrypt(
            &as_key,
            &iv,
            protected_b64.as_bytes(),
            br#"{"u":"bad","p":"tampered"}"#,
        );
        tag[0] ^= 0x01;
        format!(
            "{protected_b64}..{}.{}.{}",
            URL_SAFE_NO_PAD.encode(iv),
            URL_SAFE_NO_PAD.encode(&ct),
            URL_SAFE_NO_PAD.encode(tag),
        )
    };

    let local_table_sql = "CREATE TABLE loginsL (\
        id INTEGER PRIMARY KEY AUTOINCREMENT,\n\
        -- unique record guid\n\
        guid TEXT NOT NULL UNIQUE,\n\
        origin TEXT NOT NULL,\n\
        /* 64-bit Unix ms */\n\
        timePasswordChanged INTEGER NOT NULL,\n\
        is_deleted TINYINT NOT NULL DEFAULT 0,\n\
        secFields TEXT,\n\
        CHECK(is_deleted = 0 OR secFields IS NULL)\
    )";
    let mirror_table_sql = "CREATE TABLE loginsM (\
        id INTEGER PRIMARY KEY AUTOINCREMENT, guid TEXT NOT NULL UNIQUE, origin TEXT NOT NULL,\
        timePasswordChanged INTEGER NOT NULL, is_overridden TINYINT NOT NULL DEFAULT 0, secFields TEXT\
    )";

    let ts = 1_765_564_000_000i64;
    let old = 1_700_000_000_000i64;
    let local_rows = vec![
        row("guid-local", "https://local.example", ts, 0, &jwe_local),
        row("guid-deleted", "https://del.test", ts + 1, 1, &jwe_deleted),
        encode_record(&[
            CellVal::Null,
            CellVal::Text("guid-tombstone"),
            CellVal::Text("https://tomb.test"),
            CellVal::Int(ts + 3),
            CellVal::Int(1),
            CellVal::Null,
        ]),
        row("guid-shared", "https://shared.test", ts + 2, 0, &jwe_shared_l),
        row("", "https://noguid.example", -42, 0, &jwe_no_guid),
        row("guid-tampered", "https://bad.test", 100, 0, &bad_tag_jwe),
    ];
    let mirror_rows = vec![
        row("guid-shared", "https://shared.test", old, 0, &jwe_shared_m),
        row("guid-tombstone", "https://tomb.test", old, 0, &jwe_tomb),
        row(
            "guid-overridden",
            "https://over.test",
            old + 1,
            1,
            &jwe_overridden,
        ),
        row("guid-mirror", "https://mirror.test", ts + 999_999, 0, &jwe_mirror),
    ];
    let logins_db = build_sqlite_db(&[
        ("loginsL", local_table_sql, local_rows),
        ("loginsM", mirror_table_sql, mirror_rows),
    ]);

    crate::fixtures_out::save("logins.db", &logins_db);
    crate::fixtures_out::save("key4.db", &key4);
    let entries = match decode_browser_logins_db(&logins_db, &key4) {
        BrowserLoginsOutcome::Ready(entries) => Some(entries),
        BrowserLoginsOutcome::PrimaryPasswordProtected => None,
    }
    .expect("expected Ready outcome");
    assert_eq!(entries.len(), 4);
    assert!(entries.iter().all(|e| e.id != "guid-tombstone"));

    assert_eq!(entries[0].id, "guid-local");
    assert_eq!(entries[0].hostname, "https://local.example");
    assert_eq!(entries[0].username, "alice");
    assert_eq!(entries[0].password.as_str(), "local-pw");
    assert_eq!(entries[0].time_password_changed, 1_765_564_000_000);

    assert_eq!(entries[1].id, "guid-shared");
    assert_eq!(entries[1].password.as_str(), "from-L");

    assert_eq!(entries[2].id, "login-2");
    assert_eq!(entries[2].hostname, "https://noguid.example");
    assert_eq!(entries[2].time_password_changed, 0);

    assert_eq!(entries[3].id, "guid-mirror");
    assert_eq!(entries[3].username, "bob");
    assert_eq!(entries[3].password.as_str(), "mirror-pw");
    assert_eq!(entries[3].time_password_changed, 1_765_564_999_999);
}

#[test]
fn accepts_text_cka_label_and_detects_primary_password_protection() {
    let as_key = [0x33u8; 32];
    let hdr = r#"{"alg":"dir","enc":"A256GCM"}"#;
    let jwe = make_jwe(&as_key, &[9u8; 12], hdr, r#"{"u":"eva","p":"pw-text-a3"}"#);
    let logins_db = build_sqlite_db(&[(
        "loginsL",
        "CREATE TABLE loginsL (guid TEXT, origin TEXT, timePasswordChanged INTEGER, is_deleted TINYINT, secFields TEXT)",
        vec![encode_record(&[
            CellVal::Text("g-eva"),
            CellVal::Text("https://eva.test"),
            CellVal::Int(12345),
            CellVal::Int(0),
            CellVal::Text(&jwe),
        ])],
    )]);

    // Text a3 = "as-logins-key" accepted defensively.
    let key4_text = build_key4_db(&as_key, b"", true);
    let entries = match decode_browser_logins_db(&logins_db, &key4_text) {
        BrowserLoginsOutcome::Ready(entries) => Some(entries),
        BrowserLoginsOutcome::PrimaryPasswordProtected => None,
    }
    .expect("expected Ready");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].password.as_str(), "pw-text-a3");

    // Non-empty Primary Password triggers PrimaryPasswordProtected.
    let key4_protected = build_key4_db(&as_key, b"master-passphrase", false);
    assert_eq!(
        decode_browser_logins_db(&logins_db, &key4_protected),
        BrowserLoginsOutcome::PrimaryPasswordProtected
    );
}

#[test]
fn jwe_sec_fields_rejects_wrong_header_extra_parts_and_bad_tag() {
    let key = [0x77u8; 32];
    let iv = [0x11u8; 12];
    let pt = r#"{"u":"u","p":"p"}"#;
    let good = make_jwe(&key, &iv, r#"{"alg":"dir","enc":"A256GCM"}"#, pt);
    assert!(decrypt_sec_fields(&good, &key).is_some());

    // Wrong algorithm / encryption header rejected.
    let bad_alg = make_jwe(&key, &iv, r#"{"alg":"A256KW","enc":"A256GCM"}"#, pt);
    assert!(decrypt_sec_fields(&bad_alg, &key).is_none());
    let bad_enc = make_jwe(&key, &iv, r#"{"alg":"dir","enc":"A128GCM"}"#, pt);
    assert!(decrypt_sec_fields(&bad_enc, &key).is_none());

    // Non-empty encrypted key part rejected.
    let parts: Vec<&str> = good.split('.').collect();
    let with_ek = format!("{}.ek.{}.{}.{}", parts[0], parts[2], parts[3], parts[4]);
    assert!(decrypt_sec_fields(&with_ek, &key).is_none());

    // Extra dot / missing part rejected.
    assert!(decrypt_sec_fields(&format!("{good}.extra"), &key).is_none());
    assert!(decrypt_sec_fields(&format!("{}..{}.{}", parts[0], parts[2], parts[3]), &key).is_none());

    // Wrong key rejected.
    assert!(decrypt_sec_fields(&good, &[0x78u8; 32]).is_none());
}
