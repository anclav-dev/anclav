//! Each harness's sign-in where it really keeps it: its own variable moving
//! its folder, the API-key sign-ins, the files a logout leaves, and its
//! sign-out.

use std::process::Command;

use super::*;
use crate::accounts_opencode::sqlite3_bin;

const TOKEN: &str = "SECRET_TOKEN_VALUE";

fn put(at: &Path, text: &str) {
    fs::create_dir_all(at.parent().unwrap()).unwrap();
    fs::write(at, text).unwrap();
}

fn signed_in(places: &Places) -> Vec<Harness> {
    let ask = AccountAsk::Read {
        harnesses: Harness::ALL.to_vec(),
    };
    match answer_in(places, ask).unwrap() {
        AccountAnswer::Accounts { accounts, .. } => {
            let wire = serde_json::to_string(&accounts).unwrap();
            assert!(!wire.contains("SECRET"), "{wire}");
            accounts.into_iter().map(|a| a.harness).collect()
        }
        other => unreachable!("a read: {other:?}"),
    }
}

fn sign_out_of(places: &Places, harness: Harness) {
    let out = answer_in(places, AccountAsk::SignOut { harness, slot: None });
    assert_eq!(out, Ok(AccountAnswer::SignedOut), "{harness:?}");
}

#[test]
fn claude_code_signs_in_with_a_token_or_the_console_s_key_in_its_own_folder() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let alt = dir.path().join("claude-alt");
    let places = Places::with(&home, &[("CLAUDE_CONFIG_DIR", alt.to_str().unwrap())]);
    // The plan a logout left, without a token, in the default place: not ours.
    put(
        &home.join(".claude/.credentials.json"),
        &format!(r#"{{"claudeAiOauth":{{"accessToken":"{TOKEN}"}}}}"#),
    );
    put(
        &alt.join(".credentials.json"),
        r#"{"claudeAiOauth":{"subscriptionType":"max"}}"#,
    );
    assert!(
        signed_in(&places).is_empty(),
        "the variable's folder is the one read"
    );
    put(
        &alt.join(".claude.json"),
        &format!(
            r#"{{"primaryApiKey":"{TOKEN}","oauthAccount":{{"emailAddress":"c@example.com"}},"numStartups":4}}"#
        ),
    );
    assert_eq!(signed_in(&places), [Harness::ClaudeCode], "the Console's key");
    sign_out_of(&places, Harness::ClaudeCode);
    assert!(!alt.join(".credentials.json").exists());
    let left = fs::read_to_string(alt.join(".claude.json")).unwrap();
    assert!(
        left.contains("numStartups") && !left.contains("SECRET") && !left.contains("c@example"),
        "{left}"
    );
    assert!(signed_in(&places).is_empty());
}

#[test]
fn codex_reads_codex_home_and_a_file_of_nulls_is_no_sign_in() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let alt = dir.path().join("codex");
    let places = Places::with(&home, &[("CODEX_HOME", alt.to_str().unwrap())]);
    put(&alt.join("auth.json"), r#"{"OPENAI_API_KEY":null,"tokens":null}"#);
    assert!(signed_in(&places).is_empty());
    put(
        &alt.join("auth.json"),
        &format!(r#"{{"OPENAI_API_KEY":"{TOKEN}","tokens":null}}"#),
    );
    assert_eq!(signed_in(&places), [Harness::Codex]);
    sign_out_of(&places, Harness::Codex);
    assert!(!alt.join("auth.json").exists() && signed_in(&places).is_empty());
}

#[test]
fn copilot_reads_its_xdg_folder_too_and_signs_out_of_either_spelling() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let xdg = dir.path().join("xdg");
    let places = Places::with(&home, &[("XDG_CONFIG_HOME", xdg.to_str().unwrap())]);
    let config = xdg.join("copilot/config.json");
    put(
        &config,
        &format!(
            "// settings\n{{\"banner\":\"never\",\"lastLoggedInUser\":{{\"login\":\"me\"}},\
             \"loggedInUsers\":[{{\"login\":\"me\"}}],\"copilotTokens\":{{\"https://github.com:me\":\"{TOKEN}\"}},}}"
        ),
    );
    assert_eq!(signed_in(&places), [Harness::Copilot]);
    sign_out_of(&places, Harness::Copilot);
    let left = fs::read_to_string(&config).unwrap();
    assert!(
        left.contains("banner") && !left.contains("SECRET") && !left.contains("\"me\""),
        "{left}"
    );
    assert!(signed_in(&places).is_empty());
    let moved = dir.path().join("copilot-home");
    let places = Places::with(&home, &[("COPILOT_HOME", moved.to_str().unwrap())]);
    put(
        &moved.join("config.json"),
        r#"{"last_logged_in_user":{"login":"me"}}"#,
    );
    assert_eq!(signed_in(&places), [Harness::Copilot]);
}

#[test]
fn cursor_is_signed_in_by_its_token_in_its_xdg_folder() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let xdg = dir.path().join("xdg");
    let places = Places::with(&home, &[("XDG_CONFIG_HOME", xdg.to_str().unwrap())]);
    let auth = xdg.join("cursor/auth.json");
    put(&auth, "{}");
    assert!(signed_in(&places).is_empty(), "a logged-out file");
    put(
        &auth,
        &format!(r#"{{"accessToken":"{TOKEN}","refreshToken":"{TOKEN}"}}"#),
    );
    put(
        &xdg.join("cursor/cli-config.json"),
        r#"{"authInfo":{"email":"c@example.com"}}"#,
    );
    let ask = AccountAsk::Read {
        harnesses: vec![Harness::Cursor],
    };
    let Ok(AccountAnswer::Accounts { accounts, .. }) = answer_in(&places, ask) else {
        unreachable!("a read")
    };
    assert_eq!(accounts[0].who.as_ref().unwrap().as_str(), "c@example.com");
    sign_out_of(&places, Harness::Cursor);
    assert!(!auth.exists() && signed_in(&places).is_empty());
}

#[test]
fn kimi_reads_kimi_code_home() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let alt = dir.path().join("kimi");
    let places = Places::with(&home, &[("KIMI_CODE_HOME", alt.to_str().unwrap())]);
    put(&home.join(".kimi-code/credentials/kimi-code.json"), TOKEN);
    assert!(
        signed_in(&places).is_empty(),
        "the variable's folder is the one read"
    );
    put(
        &alt.join("credentials/kimi-code.json"),
        &format!(r#"{{"access_token":"{TOKEN}"}}"#),
    );
    assert_eq!(signed_in(&places), [Harness::Kimi]);
    sign_out_of(&places, Harness::Kimi);
    assert!(signed_in(&places).is_empty());
}

#[test]
fn opencode_reads_its_data_folder_and_the_file_opencode_db_names() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let data = dir.path().join("data");
    let legacy = data.join("opencode/auth.json");
    put(
        &legacy,
        &format!(r#"{{"openai":{{"type":"api","key":"{TOKEN}"}}}}"#),
    );
    let places = Places::with(&home, &[("XDG_DATA_HOME", data.to_str().unwrap())]);
    assert_eq!(signed_in(&places), [Harness::OpenCode]);
    let memory = Places::with(
        &home,
        &[
            ("XDG_DATA_HOME", data.to_str().unwrap()),
            ("OPENCODE_DB", ":memory:"),
        ],
    );
    assert_eq!(
        signed_in(&memory),
        [Harness::OpenCode],
        "its old file still counts"
    );
    sign_out_of(&places, Harness::OpenCode);
    assert!(!legacy.exists() && signed_in(&places).is_empty());
    // A database `OPENCODE_DB` names: a name in its data folder, or a path.
    let other = data.join("opencode/other.db");
    let sql = "CREATE TABLE `credential` (`id` text PRIMARY KEY, `integration_id` text, \
               `value` text NOT NULL);\nINSERT INTO credential VALUES ('1', 'xai', 'x');";
    let made = Command::new(sqlite3_bin()).arg(&other).arg(sql).status().unwrap();
    assert!(made.success());
    for named in ["other.db", other.to_str().unwrap()] {
        let places = Places::with(
            &home,
            &[("XDG_DATA_HOME", data.to_str().unwrap()), ("OPENCODE_DB", named)],
        );
        assert_eq!(signed_in(&places), [Harness::OpenCode], "{named}");
    }
    assert!(signed_in(&places).is_empty(), "its default database is another");
}

#[test]
fn claude_code_s_sign_out_keeps_the_mcp_servers_sign_ins() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let places = Places::with(home, &[]);
    let credentials = home.join(".claude/.credentials.json");
    put(
        &credentials,
        &format!(
            r#"{{"claudeAiOauth":{{"accessToken":"{TOKEN}"}},"organizationUuid":"o-1",
            "mcpOAuth":{{"github|1":{{"accessToken":"MCP-KEEP"}}}}}}"#
        ),
    );
    assert_eq!(signed_in(&places), [Harness::ClaudeCode]);
    sign_out_of(&places, Harness::ClaudeCode);
    let left = fs::read_to_string(&credentials).unwrap();
    assert!(
        left.contains("MCP-KEEP") && !left.contains("SECRET") && !left.contains("o-1"),
        "{left}"
    );
    assert!(signed_in(&places).is_empty());
}

#[cfg(unix)]
#[test]
fn a_linked_settings_file_is_refused_not_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let places = Places::with(home, &[]);
    let target = home.join("dotfiles/copilot.json");
    put(&target, r#"{"lastLoggedInUser":{"login":"me"},"banner":"never"}"#);
    fs::create_dir_all(home.join(".copilot")).unwrap();
    std::os::unix::fs::symlink(&target, home.join(".copilot/config.json")).unwrap();
    assert_eq!(signed_in(&places), [Harness::Copilot], "read through the link");
    let out = answer_in(
        &places,
        AccountAsk::SignOut {
            harness: Harness::Copilot,
            slot: None,
        },
    );
    assert!(out.is_err(), "the sign-out says it could not");
    assert!(
        fs::symlink_metadata(home.join(".copilot/config.json"))
            .unwrap()
            .is_symlink()
    );
    assert!(fs::read_to_string(&target).unwrap().contains("\"me\""));
}

#[cfg(unix)]
#[test]
fn a_pipe_in_a_file_s_place_holds_nothing_up() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    fs::create_dir_all(home.join(".codex")).unwrap();
    for pipe in [".codex/auth.json", ".profile"] {
        let made = Command::new("mkfifo").arg(home.join(pipe)).status().unwrap();
        assert!(made.success());
    }
    let started = Instant::now();
    assert!(signed_in(&Places::read(home)).is_empty());
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn antigravity_s_unified_session_file_picks_the_unified_token() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let places = Places::with(home, &[]);
    let agy = home.join(".gemini/antigravity-cli");
    put(
        &agy.join("antigravity-oauth-token"),
        &format!(r#"{{"token":"{TOKEN}"}}"#),
    );
    assert_eq!(
        signed_in(&places),
        [Harness::Antigravity],
        "1.5.26: the legacy token"
    );
    put(&agy.join(AGY_UNIFIED_SESSION), "");
    assert!(
        signed_in(&places).is_empty(),
        "1.5.30+: with the session file only the unified token is read"
    );
    put(
        &agy.join("antigravity-oauth-token-unified"),
        &format!(r#"{{"token":"{TOKEN}"}}"#),
    );
    assert_eq!(signed_in(&places), [Harness::Antigravity]);
    sign_out_of(&places, Harness::Antigravity);
    for f in ["antigravity-oauth-token", "antigravity-oauth-token-unified"] {
        assert!(!agy.join(f).exists(), "{f}");
    }
    assert!(
        agy.join(AGY_UNIFIED_SESSION).exists(),
        "it picks a login, it holds none"
    );
    assert!(signed_in(&places).is_empty());
}

#[test]
fn a_shell_s_export_reaches_the_ask() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    put(&home.join(".bashrc"), "export CODEX_HOME=\"$HOME/work/codex\"\n");
    put(
        &home.join("work/codex/auth.json"),
        &format!(r#"{{"OPENAI_API_KEY":"{TOKEN}"}}"#),
    );
    let ask = AccountAsk::Read {
        harnesses: vec![Harness::Codex],
    };
    let Ok(AccountAnswer::Accounts { accounts, .. }) = answer(home, ask) else {
        unreachable!("a read")
    };
    assert_eq!(accounts.len(), 1, "{accounts:?}");
}

#[cfg(unix)]
#[test]
fn a_linked_folder_is_followed_and_the_old_copy_is_overwritten() {
    use std::io::{Read as _, Seek as _};
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let places = Places::with(home, &[]);
    let real = home.join("dotfiles/claude");
    put(
        &real.join(".credentials.json"),
        &format!(r#"{{"claudeAiOauth":{{"accessToken":"{TOKEN}"}},"mcpOAuth":{{"x":{{"a":"KEEP"}}}}}}"#),
    );
    std::os::unix::fs::symlink(&real, home.join(".claude")).unwrap();
    let mut before = fs::File::open(real.join(".credentials.json")).unwrap();
    assert_eq!(signed_in(&places), [Harness::ClaudeCode]);
    sign_out_of(&places, Harness::ClaudeCode);
    assert!(fs::symlink_metadata(home.join(".claude")).unwrap().is_symlink());
    let left = fs::read_to_string(real.join(".credentials.json")).unwrap();
    assert!(left.contains("KEEP") && !left.contains("SECRET"), "{left}");
    let mut old = Vec::new();
    before.rewind().unwrap();
    before.read_to_end(&mut old).unwrap();
    assert!(
        !old.is_empty() && old.iter().all(|b| *b == 0),
        "the old copy held the token"
    );
}

#[test]
fn an_unreadable_opencode_database_claims_nothing_and_its_old_file_neither() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    put(
        &home.join(".local/share/opencode/auth.json"),
        &format!(r#"{{"openai":{{"type":"api","key":"{TOKEN}"}}}}"#),
    );
    put(
        &home.join(".local/share/opencode/opencode.db"),
        "not a database at all",
    );
    let Ok(AccountAnswer::Accounts { accounts, unreadable }) = answer_in(
        &Places::with(home, &[]),
        AccountAsk::Read {
            harnesses: vec![Harness::OpenCode],
        },
    ) else {
        unreachable!("a read");
    };
    assert!(accounts.is_empty());
    assert_eq!(unreadable, [Harness::OpenCode]);
}
