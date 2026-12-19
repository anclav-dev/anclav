#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use super::*;
use crate::runner_place::Place;

#[test]
fn a_living_place_is_kept_and_a_crashed_ones_folder_and_record_go() {
    let tmp = tempfile::tempdir().unwrap();
    let records = tmp.path().join("anclav").join(PLACE_RECORDS);
    let base = tmp.path().join("tmp");

    let alive = Place::new(&base, Some(&records)).unwrap();
    // A place whose process crashed: its record is not held any more.
    let crashed = Place::new(&base, Some(&records)).unwrap();
    let crashed_root = crashed.root().to_path_buf();
    let crashed_record = records.join(format!(
        "{}.lock",
        crashed_root.file_name().unwrap().to_string_lossy()
    ));
    // A crash: neither the folder nor the record is removed, and the lock goes.
    std::mem::forget(crashed);
    release_for_test(&crashed_record);

    assert_eq!(sweep_stale_places(&records, &base), 1);
    assert!(!crashed_root.exists(), "the crashed place's folder went");
    assert!(!crashed_record.exists(), "and its record");
    assert!(alive.root().exists(), "a living place stays");
    assert_eq!(sweep_stale_places(&records, &base), 0);
}

#[test]
fn a_record_naming_anything_but_a_place_of_ours_removes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let records = tmp.path().join(PLACE_RECORDS);
    fs::create_dir_all(&records).unwrap();
    let base = fs::canonicalize(tmp.path()).unwrap().join("tmp");
    fs::create_dir_all(&base).unwrap();
    // A 32-hex folder of this user, but not directly in the scratch base.
    let deeper = base.join("x/0123456789abcdef0123456789abcdee");
    fs::create_dir_all(&deeper).unwrap();
    let mine = tmp.path().join("keep-me");
    fs::create_dir_all(&mine).unwrap();
    let hex_link = tmp.path().join("0123456789abcdef0123456789abcdef");
    std::os::unix::fs::symlink(&mine, &hex_link).unwrap();
    for (name, target) in [
        ("a", mine.clone()),
        ("b", hex_link.clone()),
        ("c", PathBuf::from("relative")),
        ("d", deeper.clone()),
    ] {
        fs::write(
            records.join(format!("{name}.lock")),
            target.as_os_str().as_encoded_bytes(),
        )
        .unwrap();
    }
    assert_eq!(sweep_stale_places(&records, &base), 0);
    assert!(mine.exists() && hex_link.exists() && deeper.exists());
}

/// Stands in for the kernel letting go of a crashed process's lock: the record
/// is rewritten as a fresh, unlocked file with the same content.
fn release_for_test(record: &Path) {
    let text = fs::read(record).unwrap();
    fs::remove_file(record).unwrap();
    fs::write(record, text).unwrap();
}

#[test]
fn only_processes_working_inside_the_folder_are_named() {
    let text =
        "p10\nfcwd\nn/private/tmp/abc/w/build-1\np11\nfcwd\nn/private/tmp/abcd\np12\nfcwd\nn/Users/alice\n";
    assert_eq!(in_folder(text, Path::new("/private/tmp/abc")), vec![10]);
}

#[test]
fn matching_leader_and_younger_members_are_killed_reused_pgid_and_out_of_window_are_spared() {
    let t_before = "Wed Dec 17 09:59:59 2026";
    let t_leader = "Wed Dec 17 10:00:00 2026";
    let t_child = "Wed Dec 17 10:00:05 2026";
    let t_after_max_end = "Wed Dec 17 10:07:00 2026";
    let t_reused = "Thu Dec 18 12:00:00 2026";
    let t_reused_child = "Thu Dec 18 12:00:02 2026";

    let started = StartTime::parse(t_leader).unwrap();
    let max_end = started.add_secs(360); // 5 min timeout + 60s grace
    let noted = |pgid| NotedGroup {
        pgid,
        started,
        max_end,
    };

    // (1) Matching leader (pid 10) + younger member (pid 11) + old process (pid 13)
    //     + unrelated group (pid 99).
    let ps_match =
        format!("  10   10 {t_leader}\n  11   10 {t_child}\n  13   10 {t_before}\n  99   99 {t_child}\n");
    assert_eq!(in_groups(&ps_match, &[noted(10)]), vec![10, 11]);

    // (2) Reused PGID: leader pid 20 exists with a DIFFERENT start time -> kill NOTHING!
    let ps_reused = format!("  20   20 {t_reused}\n  21   20 {t_reused_child}\n");
    assert!(in_groups(&ps_reused, &[noted(20)]).is_empty());

    // (3) Dead leader (no pid 30) + surviving child (pid 31) within [started, max_end]
    //     + older process (pid 32, < started) + dead reused leader's later child
    //     (pid 33, > max_end) -> ONLY pid 31 killed!
    let ps_dead_leader = format!("  31   30 {t_child}\n  32   30 {t_before}\n  33   30 {t_after_max_end}\n");
    assert_eq!(in_groups(&ps_dead_leader, &[noted(30)]), vec![31]);

    // (4) Legacy/malformed lines (bare pgid, missing max_end, absurd span) are ignored.
    let s = started.as_unix_secs();
    let e = max_end.as_unix_secs();
    let parsed = parse_noted_groups(&format!(
        "10\n20\t{s}\n30\t{s}\t{}\n40\t{s}\t{}\n1\t{s}\t{e}\n42\t{s}\t{e}\n",
        s - 1,
        s + 99_999
    ));
    assert_eq!(parsed, vec![noted(42)]);
}

#[test]
fn completed_run_removes_its_active_pgid_file_on_normal_exit() {
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};

    let tmp = tempfile::tempdir().unwrap();
    let runs_dir = tmp.path().join(RUNS);
    let mut cmd = Command::new("/bin/sh");
    cmd.args(["-c", "exit 0"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    let limits = crate::runner_proc::Limits {
        timeout: Duration::from_secs(10),
        stop: None,
        note_group: Some(&runs_dir),
    };
    let run = crate::runner_proc::run_captured_command(&mut cmd, &limits, 4096).unwrap();
    assert_eq!(run.exit_code, 0);
    let remaining: Vec<_> = fs::read_dir(&runs_dir)
        .map(|it| it.flatten().collect())
        .unwrap_or_default();
    assert!(
        remaining.is_empty(),
        "completed run must remove its active .pgid file: {remaining:?}"
    );
}

#[test]
fn symlinked_lock_and_new_entries_in_records_are_ignored() {
    use std::os::unix::fs::symlink;
    use std::time::SystemTime;

    let tmp = tempfile::tempdir().unwrap();
    let records = tmp.path().join(PLACE_RECORDS);
    fs::create_dir_all(&records).unwrap();
    let base = fs::canonicalize(tmp.path()).unwrap().join("tmp");
    fs::create_dir_all(&base).unwrap();

    let place_a = base.join("dddddddddddddddddddddddddddddddd");
    let place_b = base.join("eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee");
    fs::create_dir_all(&place_a).unwrap();
    fs::create_dir_all(&place_b).unwrap();

    let outside_a = tmp.path().join("outside-a");
    let outside_b = tmp.path().join("outside-b");
    {
        let mut fa = File::create(&outside_a).unwrap();
        fa.write_all(place_a.as_os_str().as_encoded_bytes()).unwrap();
        let mut fb = File::create(&outside_b).unwrap();
        fb.write_all(place_b.as_os_str().as_encoded_bytes()).unwrap();
        fb.set_modified(SystemTime::now() - Duration::from_secs(120))
            .unwrap();
    }
    symlink(&outside_a, records.join("dddddddddddddddddddddddddddddddd.lock")).unwrap();
    symlink(&outside_b, records.join("eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee.new")).unwrap();

    assert_eq!(sweep_stale_places(&records, &base), 0);
    assert!(
        place_a.exists() && place_b.exists(),
        "symlinked records must never sweep"
    );
    assert!(
        outside_a.exists() && outside_b.exists(),
        "symlink targets stay intact"
    );
}

#[test]
fn stale_new_records_older_than_a_minute_are_swept_while_fresh_ones_stay() {
    use std::time::SystemTime;

    let tmp = tempfile::tempdir().unwrap();
    let records = tmp.path().join(PLACE_RECORDS);
    fs::create_dir_all(&records).unwrap();
    let base = fs::canonicalize(tmp.path()).unwrap().join("tmp");
    fs::create_dir_all(&base).unwrap();

    let stale_name = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let stale_folder = base.join(stale_name);
    fs::create_dir_all(&stale_folder).unwrap();
    let stale_record = records.join(format!("{stale_name}.new"));
    {
        let mut f = File::create(&stale_record).unwrap();
        f.write_all(stale_folder.as_os_str().as_encoded_bytes()).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(120))
            .unwrap();
    }

    let fresh_name = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    let fresh_folder = base.join(fresh_name);
    fs::create_dir_all(&fresh_folder).unwrap();
    let fresh_record = records.join(format!("{fresh_name}.new"));
    fs::write(&fresh_record, fresh_folder.as_os_str().as_encoded_bytes()).unwrap();

    // A held `.new` older than 60s must still be left alone while locked.
    let held_name = "cccccccccccccccccccccccccccccccc";
    let held_folder = base.join(held_name);
    fs::create_dir_all(&held_folder).unwrap();
    let held_record = records.join(format!("{held_name}.new"));
    let _held_lock = {
        let mut f = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&held_record)
            .unwrap();
        f.write_all(held_folder.as_os_str().as_encoded_bytes()).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(120))
            .unwrap();
        flock(&f, FlockOperation::NonBlockingLockExclusive).unwrap();
        f
    };

    assert_eq!(sweep_stale_places(&records, &base), 1);
    assert!(!stale_folder.exists(), "stale .new folder must be swept");
    assert!(!stale_record.exists(), "stale .new record must be removed");
    assert!(fresh_folder.exists(), "fresh .new folder must stay");
    assert!(fresh_record.exists(), "fresh .new record must stay");
    assert!(held_folder.exists(), "locked .new folder must stay");
    assert!(held_record.exists(), "locked .new record must stay");
}

#[test]
fn a_record_has_its_name_only_once_written_and_held() {
    let tmp = tempfile::tempdir().unwrap();
    let records = tmp.path().join(PLACE_RECORDS);
    let root = tmp.path().join("0123456789abcdef0123456789abcdef");
    fs::create_dir_all(&root).unwrap();
    let held = Record::hold(&records, &root).unwrap();
    let names: Vec<_> = fs::read_dir(&records)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["0123456789abcdef0123456789abcdef.lock".to_owned()]);
    assert_eq!(
        fs::read_to_string(records.join(&names[0])).unwrap(),
        root.display().to_string()
    );
    drop(held);
    assert!(fs::read_dir(&records).unwrap().next().is_none());
}
