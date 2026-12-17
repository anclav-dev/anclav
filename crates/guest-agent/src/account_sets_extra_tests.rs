//! Several-account tests for Antigravity (`--gemini-dir`), Cursor (`XDG_CONFIG_HOME` +
//! `CURSOR_CONFIG_DIR`), and `OpenCode` (`XDG_DATA_HOME`), including launcher
//! execution, slot isolation (no fallback to slot 1), `OwnFolder`, and `set_aside`
//! secret wiping.

use std::os::unix::fs::PermissionsExt;
use std::process::Command;

use anclav_domain::{
    Account, AccountAnswer, AccountAsk, Credential, Harness, PermissionMode, SettledSet, SlotId,
    install_plan_with_permission,
};

use super::*;
use crate::accounts::answer_with;
use crate::accounts_places::Places;

const TOKEN: &str = "sk-SLOT-SECRET";

fn slot(n: u8) -> SlotId {
    SlotId::try_from(n).unwrap()
}

fn put(home: &Path, rel: &str, text: &str) {
    let p = home.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

fn set_for(harness: Harness, slots: &[u8], active: u8) -> SettledSet {
    SettledSet {
        harness,
        slots: slots.iter().map(|n| slot(*n)).collect(),
        active: slot(active),
        remove: Vec::new(),
    }
}

fn read_accounts(home: &Path, harness: Harness) -> Vec<Account> {
    match answer_with(
        &Places::read(home),
        AccountAsk::Read {
            harnesses: vec![harness],
        },
        &|_| false,
    )
    .unwrap()
    {
        AccountAnswer::Accounts { accounts, .. } => accounts,
        other => unreachable!("expected Accounts: {other:?}"),
    }
}

fn settle_in(home: &Path, sets: Vec<SettledSet>, forget: bool) -> AccountAnswer {
    answer_with(&Places::read(home), AccountAsk::Settle { sets, forget }, &|_| {
        false
    })
    .unwrap()
}

#[test]
fn antigravity_switches_slots_wipes_both_tokens_and_passes_gemini_dir_flag() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    put(
        h,
        ".gemini/antigravity-cli/antigravity-oauth-token",
        &format!(r#"{{"access_token":"{TOKEN}"}}"#),
    );
    assert_eq!(read_accounts(h, Harness::Antigravity).len(), 1);
    assert_eq!(
        settle_in(h, vec![set_for(Harness::Antigravity, &[1, 2], 2)], false),
        AccountAnswer::Settled
    );
    assert!(
        read_accounts(h, Harness::Antigravity).is_empty(),
        "slot 2 starts signed out even though slot 1 has a token"
    );
    put(
        h,
        ".local/state/agent-accounts/antigravity/2/antigravity-cli/antigravity-oauth-token",
        TOKEN,
    );
    put(
        h,
        ".local/state/agent-accounts/antigravity/2/antigravity-cli/antigravity-oauth-token-unified",
        TOKEN,
    );
    assert_eq!(read_accounts(h, Harness::Antigravity).len(), 1);

    // Removing slot 2 wipes both token files before moving to .trash.
    assert_eq!(
        settle_in(h, vec![set_for(Harness::Antigravity, &[1], 1)], true),
        AccountAnswer::Settled
    );
    let trash = h.join(".local/state/agent-accounts/antigravity/.trash");
    let entries: Vec<_> = fs::read_dir(&trash).unwrap().flatten().collect();
    assert_eq!(entries.len(), 1);
    let wiped = entries[0].path().join("antigravity-cli");
    assert!(!wiped.join("antigravity-oauth-token").exists());
    assert!(!wiped.join("antigravity-oauth-token-unified").exists());
    assert!(
        h.join(".gemini/antigravity-cli/antigravity-oauth-token")
            .is_file()
    );

    // Launcher passes --gemini-dir right after binary (including login/auth), composes
    // with permission flags, and respects caller --gemini-dir / --help / version.
    settle_in(h, vec![set_for(Harness::Antigravity, &[1, 2], 2)], false);
    let target = h.join("fake-agy");
    fs::write(&target, "#!/bin/sh\nprintf '%s\\n' \"$@\"\n").unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o755)).unwrap();
    let plan = install_plan_with_permission(
        Harness::Antigravity,
        Credential::SignIn,
        None,
        PermissionMode::Auto,
    )
    .unwrap()
    .pop()
    .unwrap();
    let launcher = plan.launcher(target.to_str().unwrap()).unwrap();
    let script_path = h.join("agy-launcher");
    fs::write(&script_path, &launcher).unwrap();
    fs::set_permissions(&script_path, fs::Permissions::from_mode(0o755)).unwrap();

    let run = |args: &[&str]| -> Vec<String> {
        let out = Command::new(&script_path)
            .args(args)
            .env("HOME", h)
            .output()
            .unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout)
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect()
    };
    let slot2 = format!("{}/.local/state/agent-accounts/antigravity/2", h.display());
    assert_eq!(
        run(&["fix bug"]),
        ["--gemini-dir", &slot2, "--mode", "auto", "fix bug"]
    );
    assert_eq!(run(&["login"]), ["--gemini-dir", &slot2, "login"]);
    assert_eq!(
        run(&["--gemini-dir", "/custom", "hi"]),
        ["--mode", "auto", "--gemini-dir", "/custom", "hi"]
    );
    assert_eq!(
        run(&["-gemini-dir=/custom", "hi"]),
        ["--mode", "auto", "-gemini-dir=/custom", "hi"]
    );
    assert_eq!(run(&["--help"]), ["--help"]);
    assert_eq!(run(&["help"]), ["help"]);
    assert_eq!(run(&["version"]), ["version"]);
    assert_eq!(
        run(&["fix", "version"]),
        ["--gemini-dir", &slot2, "fix", "version"],
        "help/version only skips --gemini-dir when passed as $1"
    );
}

#[test]
fn cursor_slot2_never_falls_back_to_slot1_identity_and_wipes_auth_and_config() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    put(
        h,
        ".config/cursor/auth.json",
        &format!(r#"{{"accessToken":"{TOKEN}"}}"#),
    );
    put(
        h,
        ".cursor/cli-config.json",
        r#"{"authInfo":{"email":"slot1@example.com"}}"#,
    );
    put(
        h,
        ".config/cursor/cli-config.json",
        r#"{"authInfo":{"email":"slot1-cfg@example.com"}}"#,
    );
    assert_eq!(
        read_accounts(h, Harness::Cursor)[0]
            .who
            .as_ref()
            .unwrap()
            .as_str(),
        "slot1@example.com"
    );

    assert_eq!(
        settle_in(h, vec![set_for(Harness::Cursor, &[1, 2], 2)], false),
        AccountAnswer::Settled
    );
    assert!(read_accounts(h, Harness::Cursor).is_empty());

    // Slot 2 has auth.json WITHOUT cli-config.json: MUST NOT leak slot 1's email!
    put(
        h,
        ".local/state/agent-accounts/cursor/2/cursor/auth.json",
        &format!(r#"{{"accessToken":"{TOKEN}"}}"#),
    );
    let slot2_accounts = read_accounts(h, Harness::Cursor);
    assert_eq!(slot2_accounts.len(), 1);
    assert!(
        slot2_accounts[0].who.is_none(),
        "slot 2 must never fall back to slot 1's cli-config.json: {slot2_accounts:?}"
    );

    // Same isolation when CURSOR_CONFIG_DIR is set explicitly.
    let custom = h.join("custom-cursor");
    put(
        h,
        "custom-cursor/auth.json",
        &format!(r#"{{"accessToken":"{TOKEN}"}}"#),
    );
    let places_custom = Places::with(
        h,
        &[
            ("XDG_CONFIG_HOME", h.join("xdg").to_str().unwrap()),
            ("CURSOR_CONFIG_DIR", custom.to_str().unwrap()),
        ],
    );
    put(
        h,
        "xdg/cursor/auth.json",
        &format!(r#"{{"accessToken":"{TOKEN}"}}"#),
    );
    let Ok(AccountAnswer::Accounts { accounts, .. }) = answer_with(
        &places_custom,
        AccountAsk::Read {
            harnesses: vec![Harness::Cursor],
        },
        &|_| false,
    ) else {
        unreachable!("expected Accounts");
    };
    assert_eq!(accounts.len(), 1);
    assert!(accounts[0].who.is_none());

    // Add slot 2 cli-config.json and verify both files are wiped on set_aside.
    put(
        h,
        ".local/state/agent-accounts/cursor/2/cursor/cli-config.json",
        r#"{"authInfo":{"email":"slot2@example.com"}}"#,
    );
    assert_eq!(
        read_accounts(h, Harness::Cursor)[0]
            .who
            .as_ref()
            .unwrap()
            .as_str(),
        "slot2@example.com"
    );
    assert_eq!(
        settle_in(h, vec![set_for(Harness::Cursor, &[1], 1)], true),
        AccountAnswer::Settled
    );
    let trash = h.join(".local/state/agent-accounts/cursor/.trash");
    let entries: Vec<_> = fs::read_dir(&trash).unwrap().flatten().collect();
    assert_eq!(entries.len(), 1);
    let wiped = entries[0].path().join("cursor");
    assert!(!wiped.join("auth.json").exists());
    assert!(!wiped.join("cli-config.json").exists());

    // OwnFolder check for CURSOR_CONFIG_DIR.
    put(h, ".profile", "export CURSOR_CONFIG_DIR=/srv/cursor\n");
    assert_eq!(
        settle_in(h, vec![set_for(Harness::Cursor, &[1, 2], 2)], false),
        AccountAnswer::OwnFolder {
            harness: Harness::Cursor
        }
    );
}

#[test]
fn cursor_launcher_skips_xdg_export_when_cursor_config_dir_is_set() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    let lines = Harness::Cursor.account_launch().unwrap();
    let probe =
        format!("{lines}printf '%s|%s' \"${{XDG_CONFIG_HOME-none}}\" \"${{CURSOR_CONFIG_DIR-none}}\"");
    settle_in(h, vec![set_for(Harness::Cursor, &[1, 2], 2)], false);
    let slot2 = format!("{}/.local/state/agent-accounts/cursor/2", h.display());
    let run_cursor = |preset_dir: Option<&str>| {
        let mut cmd = Command::new("/bin/sh");
        cmd.arg("-c")
            .arg(&probe)
            .env("HOME", h)
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("CURSOR_CONFIG_DIR");
        if let Some(d) = preset_dir {
            cmd.env("CURSOR_CONFIG_DIR", d);
        }
        String::from_utf8(cmd.output().unwrap().stdout).unwrap()
    };
    assert_eq!(run_cursor(None), format!("{slot2}|{slot2}/cursor"));
    assert_eq!(run_cursor(Some("/custom")), "none|/custom");
}

#[test]
fn opencode_slot2_isolates_legacy_auth_and_wipes_db_wal_shm_and_auth() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    put(
        h,
        ".local/share/opencode/auth.json",
        &format!(r#"{{"openai":{{"type":"api","key":"{TOKEN}"}}}}"#),
    );
    assert_eq!(read_accounts(h, Harness::OpenCode).len(), 1);

    assert_eq!(
        settle_in(h, vec![set_for(Harness::OpenCode, &[1, 2], 2)], false),
        AccountAnswer::Settled
    );
    assert!(
        read_accounts(h, Harness::OpenCode).is_empty(),
        "slot 2 must not read slot 1's ~/.local/share/opencode/auth.json"
    );

    // Explicit absolute OPENCODE_DB also must not fall back to slot 1's legacy auth.json.
    let alt_db = h.join("alt-oc/opencode.db");
    let places_db = Places::with(h, &[("OPENCODE_DB", alt_db.to_str().unwrap())]);
    let Ok(AccountAnswer::Accounts { accounts, .. }) = answer_with(
        &places_db,
        AccountAsk::Read {
            harnesses: vec![Harness::OpenCode],
        },
        &|_| false,
    ) else {
        unreachable!("expected Accounts");
    };
    assert!(
        accounts.is_empty(),
        "OPENCODE_DB must not fall back to slot 1 auth.json"
    );

    // Put db, wal, shm, and auth.json in slot 2 and verify all four are wiped on set_aside.
    put(
        h,
        ".local/state/agent-accounts/opencode/2/opencode/opencode.db",
        "",
    );
    put(
        h,
        ".local/state/agent-accounts/opencode/2/opencode/opencode.db-wal",
        TOKEN,
    );
    put(
        h,
        ".local/state/agent-accounts/opencode/2/opencode/opencode.db-shm",
        TOKEN,
    );
    put(
        h,
        ".local/state/agent-accounts/opencode/2/opencode/auth.json",
        &format!(r#"{{"anthropic":{{"type":"api","key":"{TOKEN}"}}}}"#),
    );
    assert_eq!(
        read_accounts(h, Harness::OpenCode)[0]
            .who
            .as_ref()
            .unwrap()
            .as_str(),
        "anthropic"
    );
    assert_eq!(
        settle_in(h, vec![set_for(Harness::OpenCode, &[1], 1)], true),
        AccountAnswer::Settled
    );
    let trash = h.join(".local/state/agent-accounts/opencode/.trash");
    let entries: Vec<_> = fs::read_dir(&trash).unwrap().flatten().collect();
    assert_eq!(entries.len(), 1);
    let wiped = entries[0].path().join("opencode");
    for f in ["opencode.db", "opencode.db-wal", "opencode.db-shm", "auth.json"] {
        assert!(!wiped.join(f).exists(), "{f} should be wiped");
    }

    // OwnFolder check for OPENCODE_DB.
    put(h, ".profile", "export OPENCODE_DB=/srv/opencode.db\n");
    assert_eq!(
        settle_in(h, vec![set_for(Harness::OpenCode, &[1, 2], 2)], false),
        AccountAnswer::OwnFolder {
            harness: Harness::OpenCode
        }
    );
}
