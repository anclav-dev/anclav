//! Rowid aliases and the row cap, over databases laid out page by page.

use super::*;
use crate::sqlite_ddl::parse_create_table;

const PAGE: usize = 65_536;

enum Val<'a> {
    Null,
    Int(i8),
    Text(&'a str),
}

fn varint(mut v: u64) -> Vec<u8> {
    let mut out = vec![u8::try_from(v & 0x7f).unwrap()];
    v >>= 7;
    while v > 0 {
        out.insert(0, u8::try_from(v & 0x7f).unwrap() | 0x80);
        v >>= 7;
    }
    out
}

fn record(values: &[Val<'_>]) -> Vec<u8> {
    let (mut serials, mut body) = (Vec::new(), Vec::new());
    for v in values {
        match v {
            Val::Null => serials.extend(varint(0)),
            Val::Int(n) => {
                serials.extend(varint(1));
                body.push(n.cast_unsigned());
            }
            Val::Text(t) => {
                serials.extend(varint(t.len() as u64 * 2 + 13));
                body.extend_from_slice(t.as_bytes());
            }
        }
    }
    let mut out = varint(serials.len() as u64 + 1);
    out.extend(serials);
    out.extend(body);
    out
}

/// Writes a table leaf page holding `cells` (`(rowid, record)`) at page `num`.
fn leaf(db: &mut [u8], num: usize, cells: &[(u64, Vec<u8>)]) {
    let base = (num - 1) * PAGE;
    let hdr = base + if num == 1 { HEADER_SIZE } else { 0 };
    db[hdr] = PAGE_TABLE_LEAF;
    db[hdr + 3..hdr + 5].copy_from_slice(&u16::try_from(cells.len()).unwrap().to_be_bytes());
    let mut end = base + PAGE;
    for (i, (rowid, payload)) in cells.iter().enumerate() {
        let mut cell = varint(payload.len() as u64);
        cell.extend(varint(*rowid));
        cell.extend_from_slice(payload);
        end -= cell.len();
        db[end..end + cell.len()].copy_from_slice(&cell);
        let ptr = u16::try_from(end - base).unwrap();
        db[hdr + 8 + i * 2..hdr + 10 + i * 2].copy_from_slice(&ptr.to_be_bytes());
    }
}

/// A database whose table `t` (`sql`) is page 2 and holds `rows`.
fn database(sql: &str, rows: &[(u64, Vec<u8>)]) -> Vec<u8> {
    let mut db = vec![0u8; 2 * PAGE];
    db[..16].copy_from_slice(SQLITE_MAGIC);
    db[16..18].copy_from_slice(&1u16.to_be_bytes());
    let schema = record(&[
        Val::Text("table"),
        Val::Text("t"),
        Val::Text("t"),
        Val::Int(2),
        Val::Text(sql),
    ]);
    leaf(&mut db, 1, &[(1, schema)]);
    leaf(&mut db, 2, rows);
    db
}

#[test]
fn an_integer_primary_key_reads_as_the_rowid() {
    let rows = [
        (7, record(&[Val::Null, Val::Text("a")])),
        (42, record(&[Val::Null, Val::Text("b")])),
    ];
    let db = database(
        "CREATE TABLE t (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT)",
        &rows,
    );
    let table = read_table(&db, "t").unwrap();
    let ids: Vec<_> = table.rows.iter().map(|r| r[0].as_i64()).collect();
    assert_eq!(ids, [Some(7), Some(42)]);
    assert!(!table.truncated);

    // Not an alias: another type, DESC, or WITHOUT ROWID; the NULL stays.
    for sql in [
        "CREATE TABLE t (id INT PRIMARY KEY, name TEXT)",
        "CREATE TABLE t (id INTEGER PRIMARY KEY DESC, name TEXT)",
        "CREATE TABLE t (id INTEGER, name TEXT)",
    ] {
        let table = read_table(&database(sql, &rows), "t").unwrap();
        assert_eq!(table.rows[0][0], SqlValue::Null, "{sql}");
    }
}

#[test]
fn rowid_alias_is_found_in_each_spelling() {
    let alias = |sql: &str| parse_create_table(sql).rowid_alias;
    assert_eq!(alias("CREATE TABLE t (a TEXT, id integer primary key)"), Some(1));
    assert_eq!(
        alias("CREATE TABLE t (a TEXT, id INTEGER NOT NULL, PRIMARY KEY (id DESC))"),
        Some(1)
    );
    assert_eq!(
        alias("CREATE TABLE t (id INTEGER, b TEXT, CONSTRAINT pk PRIMARY KEY (\"id\"))"),
        Some(0)
    );
    assert_eq!(
        alias("CREATE TABLE t (id INTEGER, b TEXT, PRIMARY KEY (id, b))"),
        None
    );
    assert_eq!(
        alias("CREATE TABLE t (id INTEGER PRIMARY KEY, b TEXT) WITHOUT ROWID"),
        None
    );
    assert_eq!(alias("CREATE TABLE t (id UNSIGNED INTEGER PRIMARY KEY)"), None);
    assert_eq!(alias("CREATE TABLE t (id TEXT PRIMARY KEY)"), None);
}

#[test]
fn a_table_past_the_row_cap_says_it_was_cut() {
    let row = record(&[Val::Null]);
    let full: Vec<_> = (1..=MAX_ROWS_PER_TABLE as u64)
        .map(|i| (i, row.clone()))
        .collect();
    let table = read_table(&database("CREATE TABLE t (id INTEGER PRIMARY KEY)", &full), "t").unwrap();
    assert_eq!(table.rows.len(), MAX_ROWS_PER_TABLE);
    assert!(!table.truncated);

    let over: Vec<_> = (1..=MAX_ROWS_PER_TABLE as u64 + 1)
        .map(|i| (i, row.clone()))
        .collect();
    let table = read_table(&database("CREATE TABLE t (id INTEGER PRIMARY KEY)", &over), "t").unwrap();
    assert_eq!(table.rows.len(), MAX_ROWS_PER_TABLE);
    assert!(table.truncated);
    assert_eq!(
        table.rows.last().unwrap()[0].as_i64(),
        Some(i64::try_from(MAX_ROWS_PER_TABLE).unwrap())
    );
}
