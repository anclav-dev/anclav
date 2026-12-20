//! Unit and regression tests for `files_transfer.rs`.

use super::*;

#[test]
fn a_picked_file_is_known_by_its_token_once_and_only_the_recent_ones() {
    let t = Transfers::default();
    let first = t.pick("/tmp/a.txt".into());
    assert!(t.take("/tmp/a.txt").is_none(), "never by its path");
    assert_eq!(t.take(&first).unwrap().path, PathBuf::from("/tmp/a.txt"));
    assert!(t.take(&first).is_none());
    let old = t.pick("/old".into());
    for i in 0..PICKS_KEPT {
        t.pick(format!("/f{i}").into());
    }
    assert!(t.take(&old).is_none());
}

#[test]
fn a_temp_picked_file_deletes_its_staging_dir_when_dropped() {
    let tmp = tempfile::tempdir().unwrap();
    let staging = tmp.path().join("anclav-paste-test");
    std::fs::create_dir(&staging).unwrap();
    let file = staging.join("pasted-20261214-092015.png");
    std::fs::write(&file, b"png").unwrap();

    let t = Transfers::default();
    let token = t.pick_temp(file.clone(), staging.clone());
    assert!(staging.exists());
    let entry = t.take(&token).unwrap();
    assert_eq!(entry.path, file);
    assert!(staging.exists());
    drop(entry);
    assert!(!staging.exists(), "temp staging dir must be removed on drop");
}

#[test]
fn discard_drops_only_named_tokens_and_cleans_their_temp_dirs() {
    let tmp = tempfile::tempdir().unwrap();
    let staging1 = tmp.path().join("anclav-paste-1");
    let staging2 = tmp.path().join("anclav-paste-2");
    std::fs::create_dir(&staging1).unwrap();
    std::fs::create_dir(&staging2).unwrap();
    let file1 = staging1.join("a.png");
    let file2 = staging2.join("b.png");
    std::fs::write(&file1, b"1").unwrap();
    std::fs::write(&file2, b"2").unwrap();

    let t = Transfers::default();
    let tok1 = t.pick_temp(file1, staging1.clone());
    let tok2 = t.pick_temp(file2.clone(), staging2.clone());

    t.discard(&[tok1.clone(), "missing-token".to_owned()]);
    assert!(!staging1.exists(), "discarded token temp dir must be deleted");
    assert!(t.take(&tok1).is_none());
    assert!(staging2.exists(), "kept token temp dir must remain");
    assert_eq!(t.take(&tok2).unwrap().path, file2);
    assert!(!staging2.exists());
}

#[test]
fn a_cancel_reaches_the_transfer_it_names() {
    let t = Transfers::default();
    let running = t.start("t1");
    t.cancel("t1");
    assert!(running.is_cancelled());
    drop(running);
    assert!(t.active().running.is_empty(), "forgotten when over");
}

#[test]
fn pre_cancel_before_start_marks_transfer_cancelled_and_stays_bounded() {
    let t = Transfers::default();
    t.cancel("early-1");
    t.cancel("early-1"); // idempotent
    let running = t.start("early-1");
    assert!(
        running.is_cancelled(),
        "pre-cancelled transfer must start cancelled"
    );
    drop(running);

    // Re-using the same id later starts fresh once the pre-cancel was consumed.
    let fresh = t.start("early-1");
    assert!(!fresh.is_cancelled());
    drop(fresh);

    // Pre-cancel queue is strictly bounded to PRE_CANCELLED_MAX.
    for i in 0..(PRE_CANCELLED_MAX + 10) {
        t.cancel(&format!("flood-{i}"));
    }
    assert_eq!(t.active().pre_cancelled.len(), PRE_CANCELLED_MAX);
    assert!(!t.start("flood-0").is_cancelled(), "oldest evicted");
    assert!(
        t.start(&format!("flood-{}", PRE_CANCELLED_MAX + 9))
            .is_cancelled(),
        "newest retained"
    );
}

#[test]
fn ephemeral_pasted_file_removes_only_the_file_not_parent_dir_while_user_files_stay() {
    let tmp = tempfile::tempdir().unwrap();
    let paste_dir = tmp.path().join("tmp-paste");
    std::fs::create_dir(&paste_dir).unwrap();
    let clip_img1 = paste_dir.join("pasted-1.png");
    let clip_img2 = paste_dir.join("pasted-2.png");
    let user_file = tmp.path().join("report.pdf");
    std::fs::write(&clip_img1, b"png1").unwrap();
    std::fs::write(&clip_img2, b"png2").unwrap();
    std::fs::write(&user_file, b"pdf").unwrap();

    let t = Transfers::default();
    let staged_eph = pick_validated_paths(&t, vec![clip_img1.clone(), clip_img2.clone()], true);
    assert_eq!(staged_eph.len(), 2);
    let staged_user = pick_validated_paths(&t, vec![user_file.clone()], false);
    assert_eq!(staged_user.len(), 1);

    // Taking and dropping an ephemeral entry deletes only that single file, leaving tmp-paste and sibling intact.
    let entry1 = t.take(&staged_eph[0].token).unwrap();
    assert!(clip_img1.exists());
    drop(entry1);
    assert!(!clip_img1.exists(), "ephemeral pasted file must be deleted on drop");
    assert!(paste_dir.exists(), "shared tmp-paste dir must never be deleted");
    assert!(clip_img2.exists(), "sibling pasted file must stay intact");

    // Discarding an ephemeral token deletes its file.
    t.discard(&[staged_eph[1].token.clone()]);
    assert!(!clip_img2.exists(), "discarded ephemeral file must be deleted");
    assert!(paste_dir.exists(), "shared tmp-paste dir must still exist");

    // Non-ephemeral user files (CF_HDROP) must NEVER be deleted on take/drop or discard.
    let user_entry = t.take(&staged_user[0].token).unwrap();
    drop(user_entry);
    assert!(user_file.exists(), "user file must never be deleted");
}
