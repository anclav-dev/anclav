use std::sync::Arc;

use super::*;

/// 2026-12-10 23:00 at +03:00, an hour before a local midnight.
const LATE: i64 = 1_796_932_800;
/// That local day, as days since 1970-01-01.
const DEC_10: DayNumber = 20_797;
const HOUR: i64 = 60 * 60;

fn book(dir: &tempfile::TempDir) -> Book {
    Book::open(
        dir.path().join("activity.json"),
        jiff::tz::offset(3).to_time_zone(),
    )
}

fn on_disk(dir: &tempfile::TempDir) -> Activity {
    read_json(&dir.path().join("activity.json")).unwrap()
}

#[test]
fn a_stretch_of_use_over_midnight_counts_on_both_days() {
    let dir = tempfile::tempdir().unwrap();
    let b = book(&dir);
    b.busy_at(true, LATE);
    let open = on_disk(&dir);
    assert_eq!(open.busy_since, Some(LATE as u64), "written as use starts");
    assert!(open.days.is_empty());
    b.busy_at(false, LATE + 3 * HOUR);
    let a = on_disk(&dir);
    let days: Vec<_> = a.days.iter().map(|d| (d.day, d.active_s)).collect();
    assert_eq!(days, [(DEC_10, 3600), (DEC_10 + 1, 7200)]);
    assert_eq!(
        (a.busy_since, a.last_used),
        (None, Some((LATE + 3 * HOUR) as u64))
    );
}

#[test]
fn saying_the_same_twice_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let b = book(&dir);
    b.busy_at(false, LATE);
    assert!(!dir.path().join("activity.json").exists(), "nothing to write");
    b.busy_at(true, LATE);
    b.busy_at(true, LATE + HOUR);
    b.busy_at(false, LATE + HOUR);
    assert_eq!(on_disk(&dir).days[0].active_s, 3600);
}

#[test]
fn a_stretch_a_killed_run_left_open_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    book(&dir).busy_at(true, LATE);
    let b = book(&dir);
    assert_eq!(on_disk(&dir).busy_since, None, "not counted on as this run's");
    b.busy_at(false, LATE + HOUR);
    assert!(on_disk(&dir).days.is_empty(), "its start is not trusted");
}

#[test]
fn traffic_and_the_settings_refusals_are_counted_never_where_they_went() {
    let dir = tempfile::tempdir().unwrap();
    let b = book(&dir);
    let preset = Why::BlockedByPreset("claude-code".into());
    b.counted_at(
        Counted::Closed {
            sent: 10,
            received: 20,
        },
        LATE,
    );
    b.counted_at(
        Counted::Refused {
            dest: "statsig.example:443",
            why: &preset,
        },
        LATE,
    );
    b.counted_at(
        Counted::Refused {
            dest: "ads.example:443",
            why: &Why::BlockedByList,
        },
        LATE,
    );
    b.counted_at(
        Counted::Refused {
            dest: "10.0.0.1:22",
            why: &Why::NoExit,
        },
        LATE,
    );
    b.finish();
    let day = &on_disk(&dir).days[0];
    assert_eq!(
        (day.day, day.sent, day.received, day.blocked),
        (DEC_10, 10, 20, 2)
    );
    let by: Vec<_> = day.blocked_by.iter().map(|r| r.by.clone()).collect();
    assert_eq!(
        by,
        [
            Refuser::Preset("claude-code".into()),
            Refuser::Host("ads.example".into())
        ]
    );
    let text = std::fs::read_to_string(dir.path().join("activity.json")).unwrap();
    assert!(!text.contains("statsig") && !text.contains("10.0.0.1"), "{text}");
}

#[test]
fn counts_are_written_by_the_thread_once_they_waited() {
    let dir = tempfile::tempdir().unwrap();
    let b = Arc::new(book(&dir));
    let runs = Arc::clone(&b);
    std::thread::spawn(move || runs.run());
    b.counted_at(Counted::Closed { sent: 1, received: 1 }, LATE);
    std::thread::sleep(Duration::from_millis(100));
    assert!(!dir.path().join("activity.json").exists(), "not at once");
}
