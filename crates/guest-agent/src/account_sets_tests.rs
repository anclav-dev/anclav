use std::process::Command;

use anclav_domain::{Account, AccountAsk};

use super::*;
use crate::accounts::answer_with;
use crate::accounts_places::Places;

const TOKEN: &str = "sk-NEVER-LEAVES";

fn slot(n: u8) -> SlotId {
    SlotId::try_from(n).unwrap()
}

fn put(home: &Path, rel: &str, text: &str) {
    let p = home.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

fn codex(slots: &[u8], active: u8) -> SettledSet {
    SettledSet {
        harness: Harness::Codex,
        slots: slots.iter().map(|n| slot(*n)).collect(),
        active: slot(active),
        remove: Vec::new(),
    }
}

fn ask(home: &Path, ask: AccountAsk, busy: bool) -> AccountAnswer {
    answer_with(&Places::read(home), ask, &|h| busy && h == Harness::Codex).unwrap()
}

fn settle(home: &Path, sets: Vec<SettledSet>, busy: bool) -> AccountAnswer {
    ask(home, AccountAsk::Settle { sets, forget: false }, busy)
}

fn remove(home: &Path, sets: Vec<SettledSet>, busy: bool) -> AccountAnswer {
    ask(home, AccountAsk::Settle { sets, forget: true }, busy)
}

fn signed_in(home: &Path) -> Vec<Account> {
    match ask(
        home,
        AccountAsk::Read {
            harnesses: vec![Harness::Codex],
        },
        false,
    ) {
        AccountAnswer::Accounts { accounts, .. } => accounts,
        other => unreachable!("a read: {other:?}"),
    }
}

/// Codex's sign-in whose ID token names `email`: its claims as base64url.
fn codex_token(email: &str) -> String {
    let claims = match email {
        "first@example.com" => "eyJlbWFpbCI6ImZpcnN0QGV4YW1wbGUuY29tIn0",
        _ => "eyJlbWFpbCI6IndvcmtAZXhhbXBsZS5jb20ifQ",
    };
    format!(r#"{{"tokens":{{"id_token":"x.{claims}.y","access_token":"{TOKEN}"}}}}"#)
}

#[test]
fn a_switch_points_new_launches_at_the_account_and_moves_no_file() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    put(h, ".codex/auth.json", &codex_token("first@example.com"));
    assert_eq!(settle(h, vec![codex(&[1, 2], 2)], false), AccountAnswer::Settled);
    let root = h.join(".local/state/agent-accounts/codex");
    assert!(root.join("2").is_dir());
    assert_eq!(fs::read_to_string(root.join("active")).unwrap(), "2\n");
    assert_eq!(active(h, Harness::Codex), slot(2));
    assert!(signed_in(h).is_empty(), "the new account is not signed in yet");
    // The tool signs in into its folder, as the launcher points it there.
    put(
        h,
        ".local/state/agent-accounts/codex/2/auth.json",
        &codex_token("work@example.com"),
    );
    let who = signed_in(h)[0].who.clone().unwrap();
    assert_eq!(who.as_str(), "work@example.com");
    // Back to the first: the pointer goes, both sign-ins stay where they are,
    // even while a session runs (it keeps the account it started with).
    assert_eq!(settle(h, vec![codex(&[1, 2], 1)], true), AccountAnswer::Settled);
    assert!(!root.join("active").exists());
    assert_eq!(signed_in(h)[0].who.clone().unwrap().as_str(), "first@example.com");
    assert!(root.join("2/auth.json").is_file() && h.join(".codex/auth.json").is_file());
    let wire = serde_json::to_string(&signed_in(h)).unwrap();
    assert!(!wire.contains("NEVER"), "{wire}");
}

#[test]
fn an_account_folder_goes_only_while_no_session_runs_the_tool() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    settle(h, vec![codex(&[1, 2, 3], 3)], false);
    put(h, ".local/state/agent-accounts/codex/3/auth.json", TOKEN);
    put(
        h,
        ".local/state/agent-accounts/codex/3/sessions/x.jsonl",
        "history",
    );
    let gone = vec![codex(&[1, 2], 2)];
    let root = h.join(".local/state/agent-accounts/codex");
    // Without being asked to forget, a set that lacks it removes nothing.
    assert_eq!(settle(h, gone.clone(), false), AccountAnswer::Settled);
    assert!(root.join("3/auth.json").is_file(), "kept");
    settle(h, vec![codex(&[1, 2, 3], 3)], false);
    assert_eq!(
        remove(h, gone.clone(), true),
        AccountAnswer::InUse {
            harness: Harness::Codex
        }
    );
    assert!(root.join("3/auth.json").is_file(), "nothing changed");
    assert_eq!(active(h, Harness::Codex), slot(3), "nothing changed");
    assert_eq!(remove(h, gone, false), AccountAnswer::Settled);
    assert!(!root.join("3").exists());
    assert_eq!(active(h, Harness::Codex), slot(2));
    // Set aside with its sign-in gone at once; the history waits for a sweep.
    let aside: Vec<_> = fs::read_dir(root.join(".trash")).unwrap().flatten().collect();
    assert_eq!(aside.len(), 1);
    assert!(!aside[0].path().join("auth.json").exists());
    assert!(aside[0].path().join("sessions/x.jsonl").is_file());
    assert_eq!(sweep(h).unwrap(), AccountAnswer::Settled);
    assert!(
        fs::read_dir(root.join(".trash")).unwrap().next().is_none(),
        "sweep empties .trash and leaves the empty dir in place"
    );
}

#[test]
fn a_profile_without_accounts_leaves_only_the_tools_own_place() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    put(h, ".codex/auth.json", TOKEN);
    settle(h, vec![codex(&[1, 2], 2)], false);
    put(h, ".local/state/agent-accounts/codex/2/auth.json", TOKEN);
    // Not named: left as it is.
    assert_eq!(settle(h, Vec::new(), false), AccountAnswer::Settled);
    assert_eq!(active(h, Harness::Codex), slot(2));
    // An ordinary boot of a profile without the set: the tool's own place is
    // used, and no folder goes.
    let none = vec![SettledSet::none(Harness::Codex)];
    assert_eq!(settle(h, none.clone(), false), AccountAnswer::Settled);
    assert_eq!(active(h, Harness::Codex), SlotId::FIRST);
    assert!(h.join(".local/state/agent-accounts/codex/2/auth.json").is_file());
    // A copy that took none of the accounts: its first start removes them.
    assert_eq!(remove(h, none, false), AccountAnswer::Settled);
    sweep(h).unwrap();
    assert!(!h.join(".local/state/agent-accounts/codex/2").exists());
    assert!(h.join(".codex/auth.json").is_file(), "the first account stays");
}

#[test]
fn a_sign_out_forgets_the_account_in_use_only_and_waits_for_the_tool() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    put(h, ".codex/auth.json", TOKEN);
    settle(h, vec![codex(&[1, 2], 2)], false);
    put(h, ".local/state/agent-accounts/codex/2/auth.json", TOKEN);
    let out = ask(
        h,
        AccountAsk::SignOut {
            harness: Harness::Codex,
            slot: None,
        },
        true,
    );
    assert_eq!(
        out,
        AccountAnswer::InUse {
            harness: Harness::Codex
        }
    );
    assert!(h.join(".local/state/agent-accounts/codex/2/auth.json").is_file());
    // The host names the account: the first, whatever the pointer says.
    let first = AccountAsk::SignOut {
        harness: Harness::Codex,
        slot: Some(SlotId::FIRST),
    };
    assert_eq!(ask(h, first, false), AccountAnswer::SignedOut);
    assert!(!h.join(".codex/auth.json").exists());
    assert!(h.join(".local/state/agent-accounts/codex/2/auth.json").is_file());
    let out = ask(
        h,
        AccountAsk::SignOut {
            harness: Harness::Codex,
            slot: None,
        },
        false,
    );
    assert_eq!(out, AccountAnswer::SignedOut);
    assert!(!h.join(".local/state/agent-accounts/codex/2/auth.json").exists());
}

#[test]
fn a_set_whose_account_in_use_is_not_in_it_is_refused() {
    let home = tempfile::tempdir().unwrap();
    let out = answer_with(
        &Places::read(home.path()),
        AccountAsk::Settle {
            sets: vec![codex(&[1, 2], 3)],
            forget: false,
        },
        &|_| false,
    );
    assert!(out.is_err());
    assert!(!home.path().join(".local").exists(), "nothing made");
}

#[test]
fn a_pointer_that_is_no_small_number_means_the_tools_own_place() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    for bad in ["0", "02", "100", "../../x", "2 2", ""] {
        put(h, ".local/state/agent-accounts/codex/active", bad);
        assert_eq!(active(h, Harness::Codex), SlotId::FIRST, "{bad}");
    }
    put(h, ".local/state/agent-accounts/cursor/active", "2");
    assert_eq!(active(h, Harness::Cursor), slot(2));
}

#[test]
fn a_program_in_a_harness_folder_says_the_harness_runs() {
    let proc = tempfile::tempdir().unwrap();
    let p = proc.path();
    let link = |pid: &str, exe: &str| {
        fs::create_dir_all(p.join(pid)).unwrap();
        std::os::unix::fs::symlink(exe, p.join(pid).join("exe")).unwrap();
    };
    link("10", "/opt/harness/codex/0.174.0/bin/codex");
    link("11", "/usr/bin/bash");
    link("self", "/opt/harness/kimi/2.9.1/kimi");
    fs::create_dir_all(p.join("12")).unwrap();
    assert_eq!(running(p), BTreeSet::from([Harness::Codex]));
}

#[test]
fn the_launcher_lines_pick_the_folder_the_pointer_names() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    let lines = Harness::Codex.account_launch().unwrap();
    let script = format!("{lines}printf '%s' \"${{CODEX_HOME-none}}\"");
    let run = |preset: Option<&str>| {
        let mut cmd = Command::new("/bin/sh");
        cmd.arg("-c").arg(&script).env("HOME", h).env_remove("CODEX_HOME");
        if let Some(v) = preset {
            cmd.env("CODEX_HOME", v);
        }
        String::from_utf8(cmd.output().unwrap().stdout).unwrap()
    };
    assert_eq!(run(None), "none", "no pointer: the tool's own place");
    settle(h, vec![codex(&[1, 2], 2)], false);
    let want = format!("{}/.local/state/agent-accounts/codex/2", h.display());
    assert_eq!(run(None), want);
    assert_eq!(run(Some("/mine")), "/mine", "the person's own choice stays");
    put(h, ".local/state/agent-accounts/codex/active", "$(touch pwned)\n");
    assert_eq!(run(None), "none");
    assert!(!h.join("pwned").exists());
    // No pointer: a caller's own `_account` names nothing.
    fs::remove_file(h.join(".local/state/agent-accounts/codex/active")).unwrap();
    let out = Command::new("/bin/sh")
        .arg("-c")
        .arg(&script)
        .env("HOME", h)
        .env_remove("CODEX_HOME")
        .env("_account", "2")
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "none");
}

#[test]
fn a_link_in_the_pointers_place_is_refused_never_followed() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    put(h, "elsewhere", "keep");
    fs::create_dir_all(h.join(".local/state/agent-accounts/codex")).unwrap();
    std::os::unix::fs::symlink(
        h.join("elsewhere"),
        h.join(".local/state/agent-accounts/codex/active"),
    )
    .unwrap();
    let out = answer_with(
        &Places::read(h),
        AccountAsk::Settle {
            sets: vec![codex(&[1, 2], 2)],
            forget: false,
        },
        &|_| false,
    );
    assert!(out.is_err());
    assert_eq!(fs::read_to_string(h.join("elsewhere")).unwrap(), "keep");
}

#[test]
fn another_account_is_refused_where_the_person_set_the_tools_folder() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    put(h, ".profile", "export CODEX_HOME=/srv/codex\n");
    assert_eq!(
        settle(h, vec![codex(&[1, 2], 2)], false),
        AccountAnswer::OwnFolder {
            harness: Harness::Codex
        }
    );
    assert!(!h.join(".local/state/agent-accounts").exists(), "nothing made");
    assert_eq!(settle(h, vec![codex(&[1, 2], 1)], false), AccountAnswer::Settled);
}

#[test]
fn a_removed_account_takes_links_as_links_never_what_they_lead_to() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    put(h, "outside/secret", "keep");
    settle(h, vec![codex(&[1, 2], 2)], false);
    let two = h.join(".local/state/agent-accounts/codex/2");
    std::os::unix::fs::symlink(h.join("outside/secret"), two.join("auth.json")).unwrap();
    std::os::unix::fs::symlink(h.join("outside"), two.join("sessions")).unwrap();
    assert_eq!(remove(h, vec![codex(&[1], 1)], false), AccountAnswer::Settled);
    sweep(h).unwrap();
    assert!(!two.exists());
    assert_eq!(fs::read_to_string(h.join("outside/secret")).unwrap(), "keep");
    // A link in the trash's place is taken as a link too.
    let trash = h.join(".local/state/agent-accounts/codex/.trash");
    fs::remove_dir(&trash).unwrap();
    std::os::unix::fs::symlink(h.join("outside"), &trash).unwrap();
    sweep(h).unwrap();
    assert!(fs::symlink_metadata(&trash).is_err());
    assert_eq!(fs::read_to_string(h.join("outside/secret")).unwrap(), "keep");
}

#[test]
fn leaving_an_account_removes_its_folder_only_never_one_the_set_lacks() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    let root = h.join(".local/state/agent-accounts/codex");
    settle(h, vec![codex(&[1, 2, 3], 2)], false);
    put(h, ".local/state/agent-accounts/codex/2/auth.json", TOKEN);
    put(h, ".local/state/agent-accounts/codex/3/auth.json", TOKEN);
    // The profile knows only 1 and 2 (3 is hidden, its set lost); 2 is left.
    let mut leave = codex(&[1], 1);
    leave.remove = vec![slot(2)];
    assert_eq!(settle(h, vec![leave], false), AccountAnswer::Settled);
    sweep(h).unwrap();
    assert!(!root.join("2").exists());
    assert!(root.join("3/auth.json").is_file(), "a folder the set lacks stays");
}

#[test]
fn a_linked_trash_is_never_followed_when_an_account_is_set_aside() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    fs::create_dir_all(h.join("elsewhere")).unwrap();
    settle(h, vec![codex(&[1, 2], 2)], false);
    put(h, ".local/state/agent-accounts/codex/2/auth.json", TOKEN);
    let root = h.join(".local/state/agent-accounts/codex");
    std::os::unix::fs::symlink(h.join("elsewhere"), root.join(".trash")).unwrap();
    assert_eq!(remove(h, vec![codex(&[1], 1)], false), AccountAnswer::Settled);
    assert!(
        fs::read_dir(h.join("elsewhere")).unwrap().next().is_none(),
        "nothing moved there"
    );
    assert!(fs::symlink_metadata(root.join(".trash")).unwrap().is_dir());
    let aside: Vec<_> = fs::read_dir(root.join(".trash")).unwrap().flatten().collect();
    assert!(
        !aside[0].path().join("auth.json").exists(),
        "the sign-in went before the move"
    );
}

#[test]
fn concurrent_sweep_removing_trash_never_breaks_back_to_back_removals() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    let home = tempfile::tempdir().unwrap();
    let (h, stop) = (home.path().to_path_buf(), Arc::new(AtomicBool::new(false)));
    let (h_bg, stop_bg) = (h.clone(), Arc::clone(&stop));
    let sweeper = std::thread::spawn(move || {
        while !stop_bg.load(Ordering::Relaxed) {
            let _ = sweep(&h_bg);
        }
    });
    let places = Places::read(&h);
    for _ in 0..40 {
        let add = super::settle(&places, &[codex(&[1, 2], 2)], false, &|_| false).unwrap();
        assert_eq!(add, AccountAnswer::Settled);
        put(&h, ".local/state/agent-accounts/codex/2/auth.json", TOKEN);
        let del = super::settle(&places, &[codex(&[1], 1)], true, &|_| false).unwrap();
        assert_eq!(del, AccountAnswer::Settled);
    }
    stop.store(true, Ordering::Relaxed);
    sweeper.join().unwrap();
    assert_eq!(sweep(&h).unwrap(), AccountAnswer::Settled);
    assert!(!h.join(".local/state/agent-accounts/codex/2").exists());
}
