use std::fs;
use std::time::{Duration, Instant};

use super::*;

fn log_in(dir: &tempfile::TempDir, cap: u64, keep: usize, rate: u64, burst: u64, now: Instant) -> BoundedLog {
    let file = File::create(dir.path().join("console.log")).unwrap();
    BoundedLog::new(file, cap, keep, Budget::new(rate, burst, now))
}

#[test]
fn a_flood_never_grows_the_file_past_its_cap_and_keeps_the_newest_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let now = Instant::now();
    let mut log = log_in(&dir, 4096, 1024, u64::MAX, u64::MAX, now);
    for i in 0..10_000u32 {
        log.write(format!("line {i:05}\n").as_bytes(), now);
    }
    let text = fs::read_to_string(dir.path().join("console.log")).unwrap();
    assert!(text.len() <= 4096, "{}", text.len());
    assert!(text.ends_with("line 09999\n"), "the newest line is kept");
    assert!(text.contains("line 09990\n"), "with what came just before it");
}

#[test]
fn one_write_larger_than_the_cap_keeps_only_its_end() {
    let dir = tempfile::tempdir().unwrap();
    let now = Instant::now();
    let mut log = log_in(&dir, 100, 10, u64::MAX, u64::MAX, now);
    let big: Vec<u8> = (0..1000u32)
        .map(|i| b'a' + u8::try_from(i % 26).unwrap())
        .collect();
    log.write(&big, now);
    let on_disk = fs::read(dir.path().join("console.log")).unwrap();
    assert_eq!(on_disk.len(), 100);
    assert_eq!(on_disk.as_slice(), &big[900..]);
}

#[test]
fn output_beyond_the_rate_is_dropped_and_the_gap_is_marked() {
    let dir = tempfile::tempdir().unwrap();
    let start = Instant::now();
    let mut log = log_in(&dir, 1 << 20, 1024, 100, 1000, start);
    for _ in 0..100 {
        log.write(&[b'x'; 100], start);
    }
    let path = dir.path().join("console.log");
    assert_eq!(fs::metadata(&path).unwrap().len(), 1000, "only the burst");
    // A second later the rate allows 100 bytes again, and the gap is told.
    log.write(b"after\n", start + Duration::from_secs(1));
    let text = fs::read_to_string(&path).unwrap();
    assert!(
        text.ends_with("\n[9000 bytes of output dropped]\nafter\n"),
        "{text}"
    );
}

#[test]
fn the_budget_refills_at_its_rate_up_to_its_burst() {
    let start = Instant::now();
    let mut budget = Budget::new(1000, 2000, start);
    assert_eq!(budget.take(5000, start), 2000);
    assert_eq!(budget.take(1, start), 0);
    assert_eq!(budget.take(5000, start + Duration::from_millis(500)), 500);
    assert_eq!(
        budget.take(5000, start + Duration::from_secs(60)),
        2000,
        "never more than the burst"
    );
}
