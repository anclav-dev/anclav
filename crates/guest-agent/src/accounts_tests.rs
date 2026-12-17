use std::process::Command;

use super::*;
use crate::accounts_opencode::sqlite3_bin;

const TOKEN: &str = "gho_SECRET_TOKEN_VALUE";

fn put(home: &Path, rel: &str, text: &str) {
    let p = home.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

fn accounts(home: &Path) -> Vec<Account> {
    let ask = AccountAsk::Read {
        harnesses: Harness::ALL.to_vec(),
    };
    match answer(home, ask).unwrap() {
        AccountAnswer::Accounts { accounts, .. } => accounts,
        other => unreachable!("a read: {other:?}"),
    }
}

fn read_all(home: &Path) -> (Vec<Account>, Vec<Harness>) {
    let ask = AccountAsk::Read {
        harnesses: Harness::ALL.to_vec(),
    };
    match answer(home, ask).unwrap() {
        AccountAnswer::Accounts { accounts, unreadable } => (accounts, unreadable),
        other => unreachable!("a read: {other:?}"),
    }
}

#[test]
fn only_harnesses_signed_in_are_named_and_no_token_leaves() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    assert!(accounts(h).is_empty(), "nothing signed in");
    put(
        h,
        ".claude.json",
        r#"{"oauthAccount":{"emailAddress":"chris@example.com"}}"#,
    );
    assert!(
        accounts(h).is_empty(),
        "an account without its token is signed out"
    );
    put(
        h,
        ".claude/.credentials.json",
        &format!(r#"{{"claudeAiOauth":{{"accessToken":"{TOKEN}","subscriptionType":"pro"}}}}"#),
    );
    put(
        h,
        ".kimi-code/credentials/kimi-code.json",
        &format!(r#"{{"access_token":"{TOKEN}"}}"#),
    );
    put(h, ".copilot/config.json", r#"{"banner":"never"}"#);
    let found = accounts(h);
    let ids: Vec<Harness> = found.iter().map(|a| a.harness).collect();
    assert_eq!(ids, [Harness::ClaudeCode, Harness::Kimi], "Copilot names no user");
    let claude = &found[0];
    assert_eq!(claude.who.as_ref().unwrap().as_str(), "chris@example.com");
    assert_eq!(claude.plan.as_ref().unwrap().as_str(), "Pro");
    assert!(
        (found[1].who.is_none() && found[1].plan.is_none()),
        "Kimi keeps no name"
    );
    let wire = serde_json::to_string(&found).unwrap();
    assert!(!wire.contains("SECRET"), "{wire}");
}

#[test]
fn a_sign_out_forgets_the_token_and_keeps_the_rest() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    put(
        h,
        ".codex/auth.json",
        &format!(r#"{{"OPENAI_API_KEY":"{TOKEN}"}}"#),
    );
    put(h, ".codex/config.toml", "model = \"x\"\n");
    let out = answer(
        h,
        AccountAsk::SignOut {
            harness: Harness::Codex,
            slot: None,
        },
    );
    assert_eq!(out, Ok(AccountAnswer::SignedOut));
    assert!(!h.join(".codex/auth.json").exists());
    assert!(h.join(".codex/config.toml").exists(), "its settings stay");
    assert_eq!(
        answer(
            h,
            AccountAsk::SignOut {
                harness: Harness::Codex,
                slot: None
            }
        ),
        Ok(AccountAnswer::SignedOut),
        "signed out already"
    );
    assert_eq!(
        answer(
            h,
            AccountAsk::SignOut {
                harness: Harness::Antigravity,
                slot: None
            }
        ),
        Ok(AccountAnswer::SignedOut),
        "never signed in: nothing to forget"
    );
}

#[test]
fn copilot_signs_out_and_keeps_its_settings() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    put(
        h,
        ".copilot/config.json",
        &format!(
            r#"{{"banner":"never","last_logged_in_user":{{"host":"https://github.com","login":"me"}},
            "logged_in_users":[{{"login":"me"}}],"copilot_tokens":{{"https://github.com:me":"{TOKEN}"}}}}"#
        ),
    );
    assert_eq!(accounts(h).len(), 1);
    let out = answer(
        h,
        AccountAsk::SignOut {
            harness: Harness::Copilot,
            slot: None,
        },
    );
    assert_eq!(out, Ok(AccountAnswer::SignedOut));
    let left = fs::read_to_string(h.join(".copilot/config.json")).unwrap();
    assert!(
        left.contains("\"banner\"") && !left.contains("SECRET") && !left.contains("\"me\""),
        "{left}"
    );
    assert!(accounts(h).is_empty());
}

#[test]
fn antigravity_is_signed_in_by_its_token_file_and_signs_out_of_both() {
    const TOKEN_FILE: &str = ".gemini/antigravity-cli/antigravity-oauth-token";
    const UNIFIED: &str = ".gemini/antigravity-cli/antigravity-oauth-token-unified";
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    put(h, ".gemini/antigravity-cli/settings.json", "{}");
    put(h, TOKEN_FILE, "");
    assert!(accounts(h).is_empty(), "a file of no bytes is no sign-in");
    put(
        h,
        UNIFIED,
        &format!(r#"{{"access_token":"{TOKEN}","email":"chris@example.com"}}"#),
    );
    let found = accounts(h);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].harness, Harness::Antigravity);
    assert!(
        found[0].who.is_none() && found[0].plan.is_none(),
        "only yes or no"
    );
    let wire = serde_json::to_string(&found).unwrap();
    assert!(!wire.contains("SECRET") && !wire.contains("chris"), "{wire}");
    put(h, TOKEN_FILE, &format!(r#"{{"access_token":"{TOKEN}"}}"#));
    let out = answer(
        h,
        AccountAsk::SignOut {
            harness: Harness::Antigravity,
            slot: None,
        },
    );
    assert_eq!(out, Ok(AccountAnswer::SignedOut));
    assert!(!h.join(TOKEN_FILE).exists() && !h.join(UNIFIED).exists());
    assert!(
        h.join(".gemini/antigravity-cli/settings.json").exists(),
        "its settings stay"
    );
    assert!(accounts(h).is_empty());
}

#[cfg(unix)]
#[test]
fn a_link_in_place_of_a_token_goes_and_what_it_leads_to_stays() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    put(h, "elsewhere", "keep me");
    fs::create_dir_all(h.join(".codex")).unwrap();
    std::os::unix::fs::symlink(h.join("elsewhere"), h.join(".codex/auth.json")).unwrap();
    let out = answer(
        h,
        AccountAsk::SignOut {
            harness: Harness::Codex,
            slot: None,
        },
    );
    assert_eq!(out, Ok(AccountAnswer::SignedOut));
    assert_eq!(fs::read_to_string(h.join("elsewhere")).unwrap(), "keep me");
}

#[test]
fn opencode_reads_its_database_s_credentials_and_its_old_file_only_before_it() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    let share = h.join(".local/share/opencode");
    fs::create_dir_all(&share).unwrap();
    let db = share.join("opencode.db");

    let sql = format!(
        "CREATE TABLE `credential` (`id` text PRIMARY KEY, `integration_id` text, `label` text NOT NULL DEFAULT 'default', `value` text NOT NULL, `connector_id` text, `method_id` text, `active` integer, `time_created` integer NOT NULL DEFAULT 0, `time_updated` integer NOT NULL DEFAULT 0);\n\
         CREATE TABLE session (id TEXT PRIMARY KEY);\n\
         INSERT INTO session VALUES ('keep-me');\n\
         INSERT INTO credential (id, integration_id, value, active) VALUES ('1', 'nearai', '{{\"type\":\"key\",\"key\":\"{TOKEN}\"}}', 1);\n\
         INSERT INTO credential (id, integration_id, value, active) VALUES ('2', 'anthropic', '{{\"type\":\"key\",\"key\":\"{TOKEN}\"}}', 1);\n\
         INSERT INTO credential (id, integration_id, value, active) VALUES ('3', 'old_prov', '{{\"type\":\"key\",\"key\":\"{TOKEN}\"}}', 0);\n\
         INSERT INTO credential (id, integration_id, value) VALUES ('4', 'openai', '{{\"type\":\"key\",\"key\":\"{TOKEN}\"}}');\n\
         INSERT INTO credential (id, connector_id, value) VALUES ('5', 'mcp-x', '{{\"type\":\"key\",\"key\":\"{TOKEN}\"}}');\n"
    );
    let status = Command::new(sqlite3_bin())
        .arg(&db)
        .arg(&sql)
        .status()
        .expect("sqlite3 fixture");
    assert!(status.success());

    // Every credential names its integration: `active` only picks one of an
    // integration's, and rows it imported have none (OpenCode 2.2.5).
    let raw_db = fs::read(&db).unwrap();
    let ids = parse::opencode_db_ids(raw_db.as_slice(), None).unwrap();
    let parsed = parse::opencode_ids(&ids).unwrap();
    assert_eq!(
        parsed.who.unwrap().as_str(),
        "anthropic, nearai, old_prov, openai"
    );

    // Full accounts answer reads the integration_ids and leaks no tokens.
    let found = accounts(h);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].harness, Harness::OpenCode);
    assert_eq!(
        found[0].who.as_ref().unwrap().as_str(),
        "anthropic, nearai, old_prov, openai"
    );
    let wire = serde_json::to_string(&found).unwrap();
    assert!(!wire.contains("SECRET"), "{wire}");

    // Also place legacy auth.json to verify sign-out clears both.
    put(
        h,
        ".local/share/opencode/auth.json",
        &format!(r#"{{"openai":{{"type":"api","key":"{TOKEN}"}}}}"#),
    );
    let out = answer(
        h,
        AccountAsk::SignOut {
            harness: Harness::OpenCode,
            slot: None,
        },
    );
    assert_eq!(out, Ok(AccountAnswer::SignedOut));
    assert!(!share.join("auth.json").exists(), "legacy auth.json removed");
    assert!(db.exists(), "opencode.db kept for non-credential tables");
    assert!(accounts(h).is_empty(), "signed out cleanly");
    let left = Command::new(sqlite3_bin())
        .arg(&db)
        .arg("SELECT id FROM credential;")
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&left.stdout).trim(),
        "5",
        "a credential of no integration is not a sign-in to take"
    );

    // Once its database has the table, its old file no longer speaks: a
    // logout in OpenCode empties the table and leaves the file.
    put(
        h,
        ".local/share/opencode/auth.json",
        &format!(r#"{{"openrouter":{{"type":"api","key":"{TOKEN}"}}}}"#),
    );
    assert!(accounts(h).is_empty(), "the old file does not bring it back");
    // Before the database has it (not migrated yet), the old file is the sign-in.
    fs::remove_file(&db).unwrap();
    let legacy = accounts(h);
    assert_eq!(legacy.len(), 1);
    assert_eq!(legacy[0].who.as_ref().unwrap().as_str(), "openrouter");
    let status = Command::new(sqlite3_bin())
        .arg(&db)
        .arg("CREATE TABLE session (id TEXT PRIMARY KEY);")
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(accounts(h).len(), 1, "a database without the table yet");
}

#[test]
fn corrupt_or_unreadable_token_files_report_unreadable_not_signed_out() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    // Corrupt JSON for Codex and Cursor, corrupt SQLite for OpenCode, directory for Kimi.
    put(h, ".codex/auth.json", "{not json");
    put(h, ".config/cursor/auth.json", "<<<corrupt>>>");
    put(h, ".local/share/opencode/opencode.db", "not a sqlite file");
    fs::create_dir_all(h.join(".kimi-code/credentials/kimi-code.json")).unwrap();
    // Valid empty/0-byte files for Claude Code and Antigravity remain confirmed SignedOut.
    put(h, ".claude/.credentials.json", "{}");
    put(h, ".gemini/antigravity-cli/antigravity-oauth-token", "");

    let (found, unreadable) = read_all(h);
    assert!(found.is_empty(), "corrupt files must not claim signed in");
    assert_eq!(
        unreadable,
        [Harness::Codex, Harness::Cursor, Harness::Kimi, Harness::OpenCode,]
    );
}

#[cfg(unix)]
#[test]
fn fifo_and_unreadable_permissions_report_unreadable() {
    use std::os::unix::fs::PermissionsExt;

    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    fs::create_dir_all(h.join(".codex")).unwrap();
    let made = Command::new("mkfifo")
        .arg(h.join(".codex/auth.json"))
        .status()
        .unwrap();
    assert!(made.success());
    put(h, ".gemini/antigravity-cli/antigravity-oauth-token", "secret");
    fs::set_permissions(
        h.join(".gemini/antigravity-cli/antigravity-oauth-token"),
        fs::Permissions::from_mode(0o000),
    )
    .unwrap();

    let (found, unreadable) = read_all(h);
    assert!(found.is_empty());
    assert!(unreadable.contains(&Harness::Codex), "{unreadable:?}");
    // Running as root ignores 000 permissions, so only assert EACCES for non-root.
    if rustix::process::geteuid().as_raw() != 0 {
        assert!(unreadable.contains(&Harness::Antigravity), "{unreadable:?}");
    }
    let _ = fs::set_permissions(
        h.join(".gemini/antigravity-cli/antigravity-oauth-token"),
        fs::Permissions::from_mode(0o600),
    );
}

#[cfg(unix)]
#[test]
fn forget_wipes_read_only_token_and_preserves_hardlinked_sibling() {
    use std::os::unix::fs::PermissionsExt;

    let home = tempfile::tempdir().unwrap();
    let h = home.path();

    // Sole 0400 token file is unlinked and zeroed without EACCES.
    let ro_token = h.join(".codex/auth.json");
    put(h, ".codex/auth.json", "SECRET-0400");
    let mut ro_before = fs::File::open(&ro_token).unwrap();
    fs::set_permissions(&ro_token, fs::Permissions::from_mode(0o400)).unwrap();
    forget(&ro_token).unwrap();
    assert!(!ro_token.exists());
    let mut wiped = Vec::new();
    ro_before.read_to_end(&mut wiped).unwrap();
    assert_eq!(wiped, [0u8; 11], "sole 0400 token inode was zeroed");

    // Hardlinked sibling is never overwritten or chmod'd.
    let shared = h.join(".codex/shared.json");
    let sibling = h.join("kept-sibling.json");
    fs::write(&shared, b"KEEP-HARDLINK").unwrap();
    fs::hard_link(&shared, &sibling).unwrap();
    fs::set_permissions(&shared, fs::Permissions::from_mode(0o400)).unwrap();
    forget(&shared).unwrap();
    assert!(!shared.exists());
    assert_eq!(fs::read(&sibling).unwrap(), b"KEEP-HARDLINK");
    assert_eq!(
        fs::metadata(&sibling).unwrap().permissions().mode() & 0o777,
        0o400
    );
}
