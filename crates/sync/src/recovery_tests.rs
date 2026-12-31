use super::*;

fn file(path: &Path, bytes: usize) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, vec![b'x'; bytes]).unwrap();
}

fn batches(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn a_deleted_file_moves_in_and_a_replaced_one_is_kept_under_its_path() {
    let d = tempfile::tempdir().unwrap();
    let project = d.path().join("proj");
    let recovery = Recovery::open(d.path().join("recovered-proj"), 0);
    file(&project.join("src/a.rs"), 3);
    file(&project.join("src/b.rs"), 4);

    recovery.take(&project.join("src/a.rs"), "src/a.rs").unwrap();
    assert!(!project.join("src/a.rs").exists());
    recovery.keep(&project.join("src/b.rs"), "src/b.rs").unwrap();
    assert!(
        project.join("src/b.rs").exists(),
        "the file stays until it is replaced"
    );

    let stamp = &batches(recovery.dir())[0];
    let batch = recovery.dir().join(stamp);
    assert_eq!(fs::read(batch.join("src/a.rs")).unwrap(), b"xxx");
    assert_eq!(fs::read(batch.join("src/b.rs")).unwrap(), b"xxxx");
    // Replacing the original (as a sync write does) leaves the kept copy.
    fs::write(project.join("tmp"), b"new").unwrap();
    fs::rename(project.join("tmp"), project.join("src/b.rs")).unwrap();
    assert_eq!(fs::read(batch.join("src/b.rs")).unwrap(), b"xxxx");
}

#[test]
fn the_same_path_twice_goes_to_a_batch_of_its_own() {
    let d = tempfile::tempdir().unwrap();
    let recovery = Recovery::open(d.path().join("r"), 0);
    for _ in 0..3 {
        let f = d.path().join("a");
        file(&f, 1);
        recovery.take(&f, "a").unwrap();
    }
    let all = batches(recovery.dir());
    assert!((1..=3).contains(&all.len()), "{all:?}");
    let kept: usize = all
        .iter()
        .filter(|b| recovery.dir().join(b).join("a").exists())
        .count();
    assert_eq!(kept, all.len());
    let held = measure(recovery.dir());
    assert_eq!(
        (held.entries, held.bytes),
        (3, 3 * ENTRY_MIN_BYTES),
        "tiny files are charged a block"
    );
}

/// A batch made `hours_ago` holding one file of `bytes`.
fn old_batch(dir: &Path, hours_ago: i64, bytes: usize) -> String {
    let name = utc_stamp(now_s() - hours_ago * 3600);
    file(&dir.join(&name).join("old"), bytes);
    name
}

#[test]
fn what_the_guest_destroyed_today_is_never_evicted_and_a_full_folder_refuses() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("r");
    let young = old_batch(&dir, 1, 8000);
    let recovery = Recovery::with_budget(dir.clone(), 10_000, 0);
    let churn = d.path().join("churn");
    file(&churn, 4000);
    let refused = recovery.take(&churn, "churn").unwrap_err();
    assert!(refused.to_string().contains(RECOVERY_FULL), "{refused}");
    assert!(churn.exists(), "the change is refused, the file stays");
    assert!(dir.join(&young).join("old").exists(), "the young batch is intact");
}

#[test]
fn batches_past_the_grace_period_make_room_oldest_first() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("r");
    let older = old_batch(&dir, 49, 4000);
    let old = old_batch(&dir, 48, 4000);
    let recovery = Recovery::with_budget(dir.clone(), 10_000, 0);
    let f = d.path().join("f");
    file(&f, 4000);
    recovery.take(&f, "f").unwrap();
    let left = batches(&dir);
    assert!(!left.contains(&older), "the oldest went: {left:?}");
    assert!(left.contains(&old) || left.len() == 1, "{left:?}");
    assert!(left.iter().any(|b| dir.join(b).join("f").exists()));
}

#[test]
fn many_empty_files_fill_the_folder_too_and_one_too_large_file_is_refused() {
    let d = tempfile::tempdir().unwrap();
    let recovery = Recovery::with_budget(d.path().join("r"), 3 * ENTRY_MIN_BYTES, 0);
    for i in 0..3 {
        let f = d.path().join(format!("e{i}"));
        file(&f, 0);
        recovery.take(&f, &format!("e{i}")).unwrap();
    }
    let f = d.path().join("e3");
    file(&f, 0);
    assert!(
        recovery.take(&f, "e3").is_err(),
        "the fourth empty file does not fit"
    );
    let big = d.path().join("big");
    file(&big, 4 * 4096);
    let refused = recovery.keep(&big, "big").unwrap_err();
    // Not "full": no waiting or emptying the folder makes room for it.
    assert!(refused.to_string().contains(TOO_LARGE_TO_KEEP), "{refused}");
    assert!(!refused.to_string().contains(RECOVERY_FULL), "{refused}");
    assert_eq!(
        crate::retry::Refused::of(&refused.to_string(), false),
        crate::retry::Refused::TooLargeToKeep
    );
}

#[test]
fn batches_the_person_removes_make_room_at_once() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("r");
    let recovery = Recovery::with_budget(dir.clone(), 10_000, 0);
    let first = d.path().join("first");
    file(&first, 8000);
    recovery.take(&first, "first").unwrap();
    let next = d.path().join("next");
    file(&next, 4000);
    assert!(recovery.take(&next, "next").is_err(), "full of today's batch");
    // The person looks at it in Finder and removes it.
    for b in batches(&dir) {
        fs::remove_dir_all(dir.join(b)).unwrap();
    }
    recovery.take(&next, "next").unwrap();
    assert!(!next.exists());
}

#[test]
fn a_copy_to_a_volume_without_room_is_refused_and_leaves_nothing() {
    let d = tempfile::tempdir().unwrap();
    let recovery = Recovery::with_budget(d.path().join("r"), RECOVERY_BUDGET, u64::MAX);
    let from = d.path().join("data");
    file(&from, 10);
    fs::create_dir_all(recovery.dir()).unwrap();
    let to = recovery.dir().join("copy");
    let refused = recovery.copy_across(&from, &to).unwrap_err();
    assert!(refused.to_string().contains(RECOVERY_FULL), "{refused}");
    assert!(!to.exists());
}

#[test]
fn batches_older_than_the_age_limit_go_when_the_folder_opens() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("r");
    let max_age = i64::try_from(RECOVERY_MAX_AGE.as_secs()).unwrap();
    let expired = utc_stamp(now_s() - max_age - 60);
    let recent = utc_stamp(now_s() - max_age + 3600);
    file(&dir.join(&expired).join("a"), 1);
    file(&dir.join(&recent).join("a"), 1);
    let _recovery = Recovery::open(dir.clone(), 0);
    assert_eq!(batches(&dir), vec![recent]);
}

#[test]
fn a_removed_projects_folder_ages_out_and_goes_when_empty() {
    let d = tempfile::tempdir().unwrap();
    let gone = d.path().join(format!("{FOLDER_PREFIX}removed"));
    let max_age = i64::try_from(RECOVERY_MAX_AGE.as_secs()).unwrap();
    file(&gone.join(utc_stamp(now_s() - max_age - 60)).join("a"), 1);
    let live = d.path().join(format!("{FOLDER_PREFIX}live"));
    let today = old_batch(&live, 1, 1);
    age_out_all(d.path());
    assert!(!gone.exists(), "nothing left in it: removed");
    assert!(live.join(&today).exists());
    // Every project's start asks again; the folder is swept once.
    let later = d.path().join(format!("{FOLDER_PREFIX}later"));
    file(&later.join(utc_stamp(now_s() - max_age - 60)).join("a"), 1);
    age_out_all(d.path());
    assert!(later.exists(), "not swept again at once");
}

#[test]
fn recovery_charges_follow_eviction_and_manual_cleanup_inside_a_batch() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("r");
    let old = old_batch(&dir, 48, 4096);
    let recent = old_batch(&dir, 1, 4096);
    let manual = dir.join(&recent).join("other");
    file(&manual, 4096);
    let recovery = Recovery::with_budget(dir.clone(), 3 * ENTRY_MIN_BYTES, 0);
    let source = d.path().join("source");
    file(&source, 1);

    // The first incoming file evicts just the old batch. A second cannot fit.
    recovery.keep(&source, "first").unwrap();
    assert!(!dir.join(old).exists());
    assert!(recovery.keep(&source, "second").is_err());
    fs::remove_file(manual).unwrap();
    *recovery.measured.lock().unwrap() = Instant::now().checked_sub(MEASURE_AGAIN_AFTER).unwrap();
    recovery.keep(&source, "second").unwrap();
    assert!(recovery.keep(&source, "third").is_err());
    assert!(dir.join(recent).join("old").exists());
    let used = recovery.lock().used;
    assert_eq!((used.entries, used.bytes), (3, 3 * ENTRY_MIN_BYTES));
}

#[test]
fn failed_placement_does_not_consume_the_last_slot() {
    let d = tempfile::tempdir().unwrap();
    let recovery = Recovery::with_budget(d.path().join("r"), ENTRY_MIN_BYTES, 0);
    let source = d.path().join("source");
    file(&source, 1);
    let failed = recovery.put(&source, "failed", |_, _| Err(io::Error::other("copy failed")));
    assert!(failed.is_err());
    recovery.take(&source, "saved").unwrap();
    assert_eq!(recovery.lock().used.entries, 1);
}

#[test]
fn a_failed_eviction_stays_charged_until_the_batch_is_gone() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("r");
    let old = old_batch(&dir, 48, 1);
    let recovery = Recovery::with_budget(dir.clone(), ENTRY_MIN_BYTES, 0);
    // A regular file in place of the batch makes remove_dir_all fail even as root.
    fs::remove_dir_all(dir.join(&old)).unwrap();
    file(&dir.join(&old), 1);
    let source = d.path().join("source");
    file(&source, 1);
    for _ in 0..3 {
        assert!(recovery.take(&source, "next").is_err());
        assert!(source.exists());
        assert_eq!(recovery.lock().used.entries, 1);
    }
    fs::remove_file(dir.join(old)).unwrap();
    recovery.take(&source, "next").unwrap();
    assert_eq!(recovery.lock().used.entries, 1);
}

#[test]
fn evicting_a_saturated_batch_preserves_the_charge_for_recent_files() {
    let d = tempfile::tempdir().unwrap();
    let recovery = Recovery::with_budget(d.path().join("r"), ENTRY_MIN_BYTES, 0);
    let now = now_s();
    let mut batches = recovery.lock();
    batches.add(utc_stamp(now - secs(GRACE) - 1), charge_of(u64::MAX));
    batches.add(utc_stamp(now), charge_of(1));
    drop(batches);
    assert!(!recovery.prune(now, charge_of(1)));
    assert_eq!(recovery.lock().used.bytes, ENTRY_MIN_BYTES);
}

#[test]
fn aggregate_matches_a_full_count_after_generated_additions_and_evictions() {
    let dir = tempfile::tempdir().unwrap();
    let recovery = Recovery::with_budget(dir.path().join("history"), 64 * ENTRY_MIN_BYTES, 0);
    let mut seed = 1729_u32;
    for step in 0..2000 {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let now = 1_800_000_000 + step * 3600;
        let age = i64::from(seed % 200) * 3600;
        recovery
            .lock()
            .add(utc_stamp(now - age), charge_of(u64::from(seed % 65536)));
        recovery.prune(now, charge_of(1));
        let batches = recovery.lock();
        let bytes: u64 = batches.by_name.values().map(|c| c.bytes).sum();
        let entries: u64 = batches.by_name.values().map(|c| c.entries).sum();
        assert_eq!((batches.used.bytes, batches.used.entries), (bytes, entries));
    }
}
