use super::*;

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
        AccountAnswer::Accounts { accounts } => accounts,
        AccountAnswer::SignedOut => unreachable!("a read"),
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
        },
    );
    assert_eq!(out, Ok(AccountAnswer::SignedOut));
    assert!(!h.join(".codex/auth.json").exists());
    assert!(h.join(".codex/config.toml").exists(), "its settings stay");
    assert_eq!(
        answer(
            h,
            AccountAsk::SignOut {
                harness: Harness::Codex
            }
        ),
        Ok(AccountAnswer::SignedOut),
        "signed out already"
    );
    assert!(
        answer(
            h,
            AccountAsk::SignOut {
                harness: Harness::Antigravity
            }
        )
        .is_err(),
        "no file known to forget"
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
        },
    );
    assert_eq!(out, Ok(AccountAnswer::SignedOut));
    assert_eq!(fs::read_to_string(h.join("elsewhere")).unwrap(), "keep me");
}

#[test]
fn opencode_reads_active_credentials_from_sqlite_db_falls_back_to_auth_json_and_signs_out() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    let share = h.join(".local/share/opencode");
    fs::create_dir_all(&share).unwrap();
    let db = share.join("opencode.db");

    let sql = format!(
        "CREATE TABLE credential (id TEXT PRIMARY KEY, integration_id TEXT NOT NULL, active INTEGER NOT NULL, value TEXT);\n\
         CREATE TABLE session (id TEXT PRIMARY KEY);\n\
         INSERT INTO session VALUES ('keep-me');\n\
         INSERT INTO credential VALUES ('1', 'nearai', 1, '{{\"type\":\"key\",\"key\":\"{TOKEN}\"}}');\n\
         INSERT INTO credential VALUES ('2', 'anthropic', 1, '{{\"type\":\"key\",\"key\":\"{TOKEN}\"}}');\n\
         INSERT INTO credential VALUES ('3', 'old_prov', 0, '{{\"type\":\"key\",\"key\":\"{TOKEN}\"}}');\n"
    );
    let status = Command::new(sqlite3_bin())
        .arg(&db)
        .arg(&sql)
        .status()
        .expect("sqlite3 fixture");
    assert!(status.success());

    // Pure-Rust B-tree fallback also detects active rows only.
    let raw_db = fs::read(&db).unwrap();
    let parsed = parse::opencode_db_bytes(&raw_db).unwrap();
    assert_eq!(parsed.who.unwrap().as_str(), "anthropic, nearai");

    // Full accounts answer reads active integration_ids and leaks no tokens.
    let found = accounts(h);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].harness, Harness::OpenCode);
    assert_eq!(found[0].who.as_ref().unwrap().as_str(), "anthropic, nearai");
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
        },
    );
    assert_eq!(out, Ok(AccountAnswer::SignedOut));
    assert!(!share.join("auth.json").exists(), "legacy auth.json removed");
    assert!(db.exists(), "opencode.db kept for non-credential tables");
    assert!(accounts(h).is_empty(), "signed out cleanly");

    // Legacy auth.json fallback still works when opencode.db has no active credentials.
    put(
        h,
        ".local/share/opencode/auth.json",
        &format!(r#"{{"openrouter":{{"type":"api","key":"{TOKEN}"}}}}"#),
    );
    let legacy = accounts(h);
    assert_eq!(legacy.len(), 1);
    assert_eq!(legacy[0].who.as_ref().unwrap().as_str(), "openrouter");
}
