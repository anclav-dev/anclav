use super::*;

impl SqliteDb<'_> {
    fn parse(data: &[u8]) -> Option<SqliteDb<'_>> {
        SqliteDb::open(data, None)
    }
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

fn blank_db(page_size: usize, page_count: usize) -> Vec<u8> {
    let mut db = vec![0u8; page_size * page_count];
    db[..16].copy_from_slice(SQLITE_MAGIC);
    let raw_ps = if page_size == 65_536 {
        1u16
    } else {
        u16::try_from(page_size).unwrap()
    };
    db[16..18].copy_from_slice(&raw_ps.to_be_bytes());
    db
}

fn local_payload_len(usable: usize, payload_len: usize) -> usize {
    let max_local = usable - 35;
    let min_local = ((usable - 12) * 32 / 255) - 23;
    if payload_len <= max_local {
        payload_len
    } else {
        let k = min_local + ((payload_len - min_local) % (usable - 4));
        if k <= max_local { k } else { min_local }
    }
}

/// Builds a leaf page 1 containing `cell_count` aliased pointers to one cell
/// holding a 1-column BLOB record of `blob_len` bytes chained through overflow pages.
fn build_aliased_blob_db(page_size: usize, blob_len: usize, cell_count: u16) -> Vec<u8> {
    let serial = encode_varint((blob_len as u64) * 2 + 12);
    let hdr_len = encode_varint((1 + serial.len()) as u64);
    let mut record = Vec::with_capacity(hdr_len.len() + serial.len() + blob_len);
    record.extend_from_slice(&hdr_len);
    record.extend_from_slice(&serial);
    record.resize(record.len() + blob_len, 0xab);

    let local_len = local_payload_len(page_size, record.len());
    let overflow_bytes = record.len() - local_len;
    let per_ov = page_size - 4;
    let ov_pages = overflow_bytes.div_ceil(per_ov);
    let mut db = blank_db(page_size, 1 + ov_pages);

    let cell_off = page_size - (16 + local_len + 4);
    db[HEADER_SIZE] = PAGE_TABLE_LEAF;
    db[HEADER_SIZE + 3..HEADER_SIZE + 5].copy_from_slice(&cell_count.to_be_bytes());
    let cell_off_u16 = u16::try_from(cell_off).unwrap();
    for i in 0..usize::from(cell_count) {
        let pos = HEADER_SIZE + 8 + i * 2;
        db[pos..pos + 2].copy_from_slice(&cell_off_u16.to_be_bytes());
    }

    let mut cur = cell_off;
    for byte in encode_varint(record.len() as u64) {
        db[cur] = byte;
        cur += 1;
    }
    db[cur] = 1; // rowid = 1
    cur += 1;
    db[cur..cur + local_len].copy_from_slice(&record[..local_len]);
    cur += local_len;
    let first_ov: u32 = if ov_pages > 0 { 2 } else { 0 };
    db[cur..cur + 4].copy_from_slice(&first_ov.to_be_bytes());

    let mut written = local_len;
    for idx in 0..ov_pages {
        let page_start = (1 + idx) * page_size;
        let next_ov: u32 = if idx + 1 < ov_pages {
            u32::try_from(idx + 3).unwrap()
        } else {
            0
        };
        db[page_start..page_start + 4].copy_from_slice(&next_ov.to_be_bytes());
        let take = (record.len() - written).min(per_ov);
        db[page_start + 4..page_start + 4 + take].copy_from_slice(&record[written..written + take]);
        written += take;
    }
    db
}

#[test]
fn parses_create_table_columns_including_constraints_and_quotes() {
    let cols =
        parse_create_table("CREATE TABLE nssPrivate (id PRIMARY KEY, a11 BLOB, \"a102\" BLOB, UNIQUE(id))")
            .columns;
    assert_eq!(cols, vec!["id", "a11", "a102"]);
}

#[test]
fn parses_create_table_columns_with_sql_comments_and_check_constraints() {
    let sql = r"CREATE TABLE loginsL (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        -- unique login guid, e.g. 'abc,def'
        guid TEXT NOT NULL UNIQUE,
        origin TEXT NOT NULL,
        /* 64-bit ms timestamp */
        timePasswordChanged INTEGER NOT NULL,
        is_deleted TINYINT NOT NULL DEFAULT 0,
        secFields TEXT,
        /* Constraints */
        CHECK(is_deleted = 0 OR secFields IS NULL)
    )";
    let cols = parse_create_table(sql).columns;
    assert_eq!(
        cols,
        vec![
            "id",
            "guid",
            "origin",
            "timePasswordChanged",
            "is_deleted",
            "secFields"
        ]
    );
}

#[test]
fn sql_value_as_i64_preserves_64bit_timestamps_and_negatives() {
    assert_eq!(SqlValue::Int(1_765_564_000_000).as_i64(), Some(1_765_564_000_000));
    assert_eq!(SqlValue::Int(1_765_564_000_000).as_u32(), None);
    assert_eq!(SqlValue::Int(-5).as_i64(), Some(-5));
    assert_eq!(SqlValue::Null.as_i64(), None);
}

#[test]
fn rejects_non_sqlite_input_cleanly() {
    assert!(read_table(b"not sqlite", "metadata").is_none());
    assert!(read_table(&[], "metadata").is_none());
    assert!(has_table_in(&b"not sqlite"[..], None, "metadata").is_none());
}

#[test]
fn rejects_self_looping_and_cyclic_overflow_pages() {
    let mut self_loop = build_aliased_blob_db(512, 1800, 1);
    // Point overflow page 2 back to itself.
    self_loop[512..516].copy_from_slice(&2u32.to_be_bytes());
    let ctx = SqliteDb::parse(&self_loop).unwrap();
    assert!(ctx.read_btree_table(1).is_none());

    let mut two_cycle = build_aliased_blob_db(512, 1800, 1);
    // Page 2 -> Page 3 -> Page 2 cycle (payload needs >= 3 overflow pages).
    two_cycle[512..516].copy_from_slice(&3u32.to_be_bytes());
    two_cycle[1024..1028].copy_from_slice(&2u32.to_be_bytes());
    let ctx = SqliteDb::parse(&two_cycle).unwrap();
    assert!(ctx.read_btree_table(1).is_none());

    let mut back_to_leaf = build_aliased_blob_db(512, 1800, 1);
    // Page 2 -> Page 1 (back to the leaf page itself).
    back_to_leaf[512..516].copy_from_slice(&1u32.to_be_bytes());
    let ctx = SqliteDb::parse(&back_to_leaf).unwrap();
    assert!(ctx.read_btree_table(1).is_none());
}

#[test]
fn rejects_aliased_cells_exceeding_cumulative_payload_budget() {
    // Valid baseline: 2 aliased 40 KiB rows (~80 KiB) stay well within 4 MiB.
    let small = build_aliased_blob_db(4096, 40_000, 2);
    crate::fixtures_out::save("sqlite-aliased.db", &small);
    let ctx = SqliteDb::parse(&small).unwrap();
    let (rows, truncated) = ctx.read_btree_table(1).unwrap();
    assert_eq!(rows.len(), 2);
    assert!(!truncated);

    // Amplification: 150 aliased pointers to the same 40 KiB cell (~6 MiB > 4 MiB cap).
    let amplified = build_aliased_blob_db(4096, 40_000, 150);
    let ctx = SqliteDb::parse(&amplified).unwrap();
    assert!(ctx.read_btree_table(1).is_none());
}

#[test]
fn rejects_interior_page_exceeding_dfs_stack_cap() {
    let mut db = blank_db(65_536, 1);
    db[HEADER_SIZE] = PAGE_TABLE_INTERIOR;
    let over_cap = u16::try_from(MAX_STACK_LEN + 10).unwrap();
    db[HEADER_SIZE + 3..HEADER_SIZE + 5].copy_from_slice(&over_cap.to_be_bytes());
    let ctx = SqliteDb::parse(&db).unwrap();
    assert!(ctx.read_btree_table(1).is_none());
}

fn test_wal_checksum(data: &[u8], big_endian: bool, init: (u32, u32)) -> (u32, u32) {
    let (mut s0, mut s1) = init;
    for chunk in data.chunks_exact(8) {
        let (x0, x1) = if big_endian {
            (
                u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]),
                u32::from_be_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]),
            )
        } else {
            (
                u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]),
                u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]),
            )
        };
        s0 = s0.wrapping_add(x0).wrapping_add(s1);
        s1 = s1.wrapping_add(x1).wrapping_add(s0);
    }
    (s0, s1)
}

struct WalFrame<'a>(u32, u32, (u32, u32), &'a [u8]);

fn build_wal(page_size: usize, big_endian: bool, salt: (u32, u32), frames: &[WalFrame<'_>]) -> Vec<u8> {
    let mut wal = Vec::new();
    let magic: u32 = if big_endian { 0x377f_0683 } else { 0x377f_0682 };
    wal.extend_from_slice(&magic.to_be_bytes());
    wal.extend_from_slice(&3_007_000u32.to_be_bytes());
    wal.extend_from_slice(&u32::try_from(page_size).unwrap().to_be_bytes());
    wal.extend_from_slice(&1u32.to_be_bytes()); // checkpoint seq
    wal.extend_from_slice(&salt.0.to_be_bytes());
    wal.extend_from_slice(&salt.1.to_be_bytes());
    let mut running = test_wal_checksum(&wal[..24], big_endian, (0, 0));
    wal.extend_from_slice(&running.0.to_be_bytes());
    wal.extend_from_slice(&running.1.to_be_bytes());

    for WalFrame(pno, db_size, frame_salt, page) in frames {
        assert_eq!(page.len(), page_size);
        let mut hdr = [0u8; 24];
        hdr[0..4].copy_from_slice(&pno.to_be_bytes());
        hdr[4..8].copy_from_slice(&db_size.to_be_bytes());
        hdr[8..12].copy_from_slice(&frame_salt.0.to_be_bytes());
        hdr[12..16].copy_from_slice(&frame_salt.1.to_be_bytes());
        running = test_wal_checksum(&hdr[..8], big_endian, running);
        running = test_wal_checksum(page, big_endian, running);
        hdr[16..20].copy_from_slice(&running.0.to_be_bytes());
        hdr[20..24].copy_from_slice(&running.1.to_be_bytes());
        wal.extend_from_slice(&hdr);
        wal.extend_from_slice(page);
    }
    wal
}

#[test]
fn apply_wal_replays_committed_frames_ignores_uncommitted_and_stale_salts() {
    let ps = 512;
    let base = blank_db(ps, 1);
    let mut page1_committed = base.clone();
    page1_committed[100] = 0x42;
    let page2_committed = vec![0x77u8; ps];
    let page2_uncommitted = vec![0x99u8; ps];
    let page2_stale = vec![0xeeu8; ps];

    let salt = (0x1234_5678, 0x9abc_def0);
    let stale_salt = (0x1111_1111, 0x2222_2222);

    // Frame 1 (non-commit) + Frame 2 (commit, db_size = 2) + Frame 3 (uncommitted, db_size = 0)
    // + Frame 4 (stale salt with db_size = 2, must not be applied).
    for big_endian in [false, true] {
        let wal = build_wal(
            ps,
            big_endian,
            salt,
            &[
                WalFrame(1, 0, salt, &page1_committed),
                WalFrame(2, 2, salt, &page2_committed),
                WalFrame(2, 0, salt, &page2_uncommitted),
                WalFrame(2, 2, stale_salt, &page2_stale),
            ],
        );
        crate::fixtures_out::save(&format!("sqlite-wal-{big_endian}.db"), &base);
        crate::fixtures_out::save(&format!("sqlite-wal-{big_endian}.wal"), &wal);
        let merged = apply_wal(&base, &wal).expect("committed WAL frames applied");
        assert_eq!(merged.len(), ps * 2);
        assert_eq!(merged[100], 0x42);
        assert_eq!(&merged[ps..ps * 2], page2_committed.as_slice());

        // Corrupting WAL header checksum rejects the WAL cleanly.
        let mut bad_hdr = wal.clone();
        bad_hdr[31] ^= 0xff;
        assert!(apply_wal(&base, &bad_hdr).is_none());

        // Page-size mismatch rejects the WAL cleanly.
        let wrong_base = blank_db(1024, 1);
        assert!(apply_wal(&wrong_base, &wal).is_none());
    }

    // WAL with only an uncommitted frame (no commit marker) returns None.
    let uncommitted_only = build_wal(ps, false, salt, &[WalFrame(1, 0, salt, &page1_committed)]);
    assert!(apply_wal(&base, &uncommitted_only).is_none());
}

#[test]
fn read_table_with_wal_sees_uncheckpointed_live_sqlite3_rows() {
    use std::io::{self, BufRead, Write};
    use std::path::PathBuf;
    use std::process::{Command, Stdio};

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    let dir = std::env::temp_dir().join(format!("anclav-wal-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let _guard = Cleanup(dir.clone());
    let db_path = dir.join("logins.db");
    let wal_path = dir.join("logins.db-wal");

    let init_sql = "PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0; \
                    CREATE TABLE loginsL (guid TEXT, origin TEXT); \
                    INSERT INTO loginsL VALUES ('g1', 'https://one.test');";
    let Ok(mut init) = Command::new("sqlite3")
        .arg("-bail")
        .arg(&db_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
    else {
        eprintln!("no sqlite3 here: skipped");
        return;
    };
    init.stdin.take().unwrap().write_all(init_sql.as_bytes()).unwrap();
    assert!(init.wait_with_output().unwrap().status.success());

    // Keep an active sqlite3 session holding an uncheckpointed insert in `-wal`.
    let mut writer = Command::new("sqlite3")
        .arg("-bail")
        .arg(&db_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writer
        .stdin
        .as_mut()
        .unwrap()
        .write_all(
            b"PRAGMA wal_autocheckpoint=0;\n\
              INSERT INTO loginsL VALUES ('g2', 'https://two.test');\n\
              SELECT 'ready';\n",
        )
        .unwrap();
    writer.stdin.as_mut().unwrap().flush().unwrap();

    let mut reader = io::BufReader::new(writer.stdout.take().unwrap());
    let mut line = String::new();
    let mut ready = false;
    while reader.read_line(&mut line).unwrap() > 0 {
        if line.trim() == "ready" {
            ready = true;
            break;
        }
        line.clear();
    }
    assert!(ready, "live sqlite3 writer did not commit");

    let db_bytes = std::fs::read(&db_path).unwrap();
    let wal_bytes = std::fs::read(&wal_path).unwrap();
    assert!(!wal_bytes.is_empty(), "expected uncheckpointed WAL frames");
    crate::fixtures_out::save("sqlite-live.db", &db_bytes);
    crate::fixtures_out::save("sqlite-live.wal", &wal_bytes);

    let table = read_table_with_wal(&db_bytes, Some(&wal_bytes), "loginsL").unwrap();
    let origins: Vec<&str> = table
        .rows
        .iter()
        .filter_map(|r| r.get(1).and_then(SqlValue::as_text))
        .collect();
    assert!(origins.contains(&"https://one.test"), "{origins:?}");
    assert!(origins.contains(&"https://two.test"), "{origins:?}");

    drop(writer.stdin.take());
    assert!(writer.wait().unwrap().success());
}
