#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use tempfile::TempDir;

use super::*;

fn tools_with(dir: &Path, names: &[&str]) -> DeveloperTools {
    fs::create_dir_all(dir).unwrap();
    for name in names {
        let path = dir.join(name);
        fs::write(&path, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    DeveloperTools::default().with_dir(dir)
}

#[test]
fn a_developer_tool_is_found_and_anything_else_is_not() {
    let tmp = TempDir::new().unwrap();
    let gate = ToolGate::new(tools_with(&tmp.path().join("bin"), &["xcodebuild"]));
    assert_eq!(gate.ask("xcodebuild"), Answer::Found);
    assert_eq!(gate.ask("pbpaste"), Answer::NotFound);
    assert_eq!(gate.ask("../bin/xcodebuild"), Answer::NotAName);
    assert_eq!(gate.ask("/usr/bin/xcrun"), Answer::NotAName);
}

#[test]
fn new_names_are_rate_limited_while_names_already_asked_stay_free() {
    let tmp = TempDir::new().unwrap();
    let start = Instant::now();
    let gate = ToolGate::starting_at(tools_with(&tmp.path().join("bin"), &["tool"]), start);
    assert_eq!(gate.ask_at("tool", start), Answer::Found);
    for i in 1..NEW_NAMES_BURST {
        assert_eq!(gate.ask_at(&format!("guess{i}"), start), Answer::NotFound);
    }
    assert_eq!(
        gate.ask_at("one-more", start),
        Answer::Limited,
        "the burst is spent"
    );
    assert_eq!(
        gate.ask_at("tool", start),
        Answer::Found,
        "asked before: answered from memory"
    );
    assert_eq!(gate.ask_at("guess1", start), Answer::NotFound);

    let later = start + REFILL_EVERY;
    assert_eq!(
        gate.ask_at("one-more", later),
        Answer::NotFound,
        "one token came back"
    );
    assert_eq!(gate.ask_at("another", later), Answer::Limited);
    let much_later = start + REFILL_EVERY * 1000;
    for i in 0..NEW_NAMES_BURST {
        assert_ne!(gate.ask_at(&format!("x{i}"), much_later), Answer::Limited);
    }
    assert_eq!(
        gate.ask_at("over", much_later),
        Answer::Limited,
        "never more than a burst"
    );
}

#[test]
fn one_run_asks_about_a_bounded_number_of_names() {
    let start = Instant::now();
    let gate = ToolGate::starting_at(DeveloperTools::default(), start);
    let mut now = start;
    let mut asked = 0;
    while asked < MAX_NAMES_PER_RUN {
        now += REFILL_EVERY * NEW_NAMES_BURST;
        for _ in 0..NEW_NAMES_BURST {
            if asked < MAX_NAMES_PER_RUN {
                assert_eq!(gate.ask_at(&format!("n{asked}"), now), Answer::NotFound);
                asked += 1;
            }
        }
    }
    now += REFILL_EVERY * NEW_NAMES_BURST;
    assert_eq!(gate.ask_at("one-too-many", now), Answer::Limited);
    assert_eq!(
        gate.ask_at("n0", now),
        Answer::NotFound,
        "old answers still stand"
    );
}

#[test]
fn a_question_leaves_no_trace_of_its_name_in_the_log() {
    let gate = ToolGate::new(DeveloperTools::default());
    // Token-shaped (a GitHub token's form), made here so no token sits in the source.
    let token = format!("ghp_{}", "x1Y2".repeat(9));
    let _ = gate.ask(&token);
    let _ = gate.ask("hunter2");
    assert!(
        crate::diag::written()
            .iter()
            .all(|l| !l.contains(&token) && !l.contains("hunter2")),
        "{:?}",
        crate::diag::written()
    );
}
