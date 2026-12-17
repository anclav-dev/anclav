//! Every harness's sign-in, in a real machine (part of the `vm` test binary, ADR
//! 0010): each tool's own sign-in files, in the format its pinned version
//! writes, with made-up values, put where it keeps them in the machine's
//! user's home; the app says «signed in» (with the account where the tool
//! names one), and none of the tokens; once the files go, by the app's
//! sign-out or by hand, it says signed out.

use std::io::Write;
use std::process::{Command, Stdio};

use super::{Anclav, one_vm};

const ID: &str = "accounts-every";
/// Stands for every token: it must never come out.
const TOKEN: &str = "NEVER-LEAVES-THE-MACHINE";

/// One sign-in: the shell lines that write it, what the app then says, and
/// how it goes: the app's sign-out of the harness, or the shell lines given.
struct Case {
    what: &'static str,
    write: String,
    told: &'static str,
    gone_by: Gone,
}

enum Gone {
    SignOut(&'static str),
    Shell(&'static str),
}

fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().fold(0u32, |a, &b| (a << 8) | u32::from(b)) << (8 * (3 - chunk.len()));
        for i in 0..4 {
            out.push(if i <= chunk.len() {
                char::from(A[((n >> (18 - 6 * i)) & 63) as usize])
            } else {
                '='
            });
        }
    }
    out
}

/// A JWT's part: base64url without padding.
fn part(bytes: &[u8]) -> String {
    base64(bytes)
        .trim_end_matches('=')
        .replace('+', "-")
        .replace('/', "_")
}

/// `text` written to `path` in the machine, its folder made first, private.
fn put(path: &str, text: &str) -> String {
    format!(
        "umask 077; mkdir -p \"$(dirname {path})\" && printf '%s' '{}' | base64 -d > {path}\n",
        base64(text.as_bytes())
    )
}

/// `OpenCode` 2.2.5's database, made here with this computer's `sqlite3`: its
/// `credential` table as its migrations leave it, one credential imported the
/// way it imports them (no `active`).
fn opencode_db() -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("opencode.db");
    let sql = format!(
        "PRAGMA journal_mode=WAL;\n\
         CREATE TABLE `credential` (`id` text PRIMARY KEY, `integration_id` text, `label` text NOT NULL, \
         `value` text NOT NULL, `connector_id` text, `method_id` text, `active` integer, \
         `time_created` integer NOT NULL, `time_updated` integer NOT NULL);\n\
         CREATE TABLE `session` (`id` text PRIMARY KEY);\n\
         INSERT INTO credential (id, integration_id, label, value, time_created, time_updated) VALUES \
         ('cred_01', 'anthropic', 'default', '{{\"type\":\"oauth\",\"methodID\":\"oauth\",\"refresh\":\"{TOKEN}\",\
         \"access\":\"{TOKEN}\",\"expires\":1}}', 1, 1);\n\
         PRAGMA journal_mode=DELETE;\n"
    );
    let mut child = Command::new("sqlite3")
        .arg(&db)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(sql.as_bytes()).unwrap();
    assert!(child.wait().unwrap().success());
    std::fs::read(&db).unwrap()
}

/// The tools that name the account: Claude Code and Codex, by an account and by a key.
fn account_cases() -> Vec<Case> {
    let claims =
        br#"{"email":"chris@example.com","https://api.openai.com/auth":{"chatgpt_plan_type":"plus"}}"#;
    let jwt = format!(
        "{}.{}.{}",
        part(br#"{"alg":"RS256"}"#),
        part(claims),
        part(TOKEN.as_bytes())
    );
    vec![
        Case {
            what: "claude-code, the Console's key",
            write: put(
                "~/.claude.json",
                &format!(r#"{{"numStartups":2,"primaryApiKey":"sk-ant-api03-{TOKEN}"}}"#),
            ),
            told: "claude-code  signed in",
            gone_by: Gone::SignOut("claude-code"),
        },
        Case {
            what: "claude-code, a Claude account",
            write: put(
                "~/.claude/.credentials.json",
                &format!(
                    r#"{{"claudeAiOauth":{{"accessToken":"sk-ant-oat01-{TOKEN}","refreshToken":"sk-ant-ort01-{TOKEN}","expiresAt":1893456000000,"scopes":["user:inference"],"subscriptionType":"pro"}},"mcpOAuth":{{"github|1":{{"accessToken":"MCP-STAYS"}}}}}}"#
                ),
            ) + &put(
                "~/.claude.json",
                r#"{"numStartups":1,"oauthAccount":{"emailAddress":"chris@example.com","displayName":"Chris"}}"#,
            ),
            told: "claude-code  chris@example.com · Pro",
            gone_by: Gone::SignOut("claude-code"),
        },
        Case {
            what: "codex, a ChatGPT account",
            write: put(
                "~/.codex/auth.json",
                &format!(
                    r#"{{"OPENAI_API_KEY":null,"tokens":{{"id_token":"{jwt}","access_token":"{TOKEN}","refresh_token":"{TOKEN}","account_id":"acc-1"}},"last_refresh":"2026-12-01T00:00:00Z"}}"#
                ),
            ),
            told: "codex        chris@example.com · Plus",
            gone_by: Gone::SignOut("codex"),
        },
        Case {
            what: "codex, an API key in CODEX_HOME from ~/.profile",
            write: "echo 'export CODEX_HOME=\"$HOME/work-codex\"' >> ~/.profile\n".to_owned()
                + &put(
                    "~/work-codex/auth.json",
                    &format!(r#"{{"OPENAI_API_KEY":"sk-proj-{TOKEN}","tokens":null,"last_refresh":null}}"#),
                ),
            told: "codex        signed in",
            gone_by: Gone::SignOut("codex"),
        },
    ]
}

/// The others, by their files.
fn file_cases() -> Vec<Case> {
    let agy = ".gemini/antigravity-cli";
    let google = format!(
        r#"{{"access_token":"ya29.{TOKEN}","token_type":"Bearer","refresh_token":"1//{TOKEN}","expiry":"2026-12-31T00:00:00Z"}}"#
    );
    let db = opencode_db();
    vec![
        Case {
            what: "copilot",
            write: put(
                "~/.copilot/config.json",
                &format!(
                    "// Copilot CLI settings\n{{\"banner\":\"never\",\"lastLoggedInUser\":{{\"host\":\"https://github.com\",\"login\":\"chris-gh\"}},\
                     \"loggedInUsers\":[{{\"host\":\"https://github.com\",\"login\":\"chris-gh\"}}],\
                     \"copilotTokens\":{{\"https://github.com:chris-gh\":\"gho_{TOKEN}\"}}}}\n"
                ),
            ),
            told: "copilot      chris-gh",
            gone_by: Gone::SignOut("copilot"),
        },
        Case {
            what: "cursor",
            write: put(
                "~/.config/cursor/auth.json",
                &format!(r#"{{"accessToken":"{TOKEN}","refreshToken":"{TOKEN}"}}"#),
            ) + &put(
                "~/.config/cursor/cli-config.json",
                r#"{"version":1,"authInfo":{"email":"chris@example.com","displayName":"Chris"}}"#,
            ),
            told: "cursor       chris@example.com",
            gone_by: Gone::SignOut("cursor"),
        },
        Case {
            what: "kimi",
            write: put(
                "~/.kimi-code/credentials/kimi-code.json",
                &format!(
                    r#"{{"access_token":"{TOKEN}","refresh_token":"{TOKEN}","expires_at":1893456000,"scope":"kimi-code","token_type":"Bearer"}}"#
                ),
            ),
            told: "kimi         signed in",
            gone_by: Gone::SignOut("kimi"),
        },
        Case {
            what: "opencode, its 2.2 database",
            write: format!(
                "mkdir -p ~/.local/share/opencode && printf '%s' '{}' | base64 -d > ~/.local/share/opencode/opencode.db\n",
                base64(&db)
            ),
            told: "opencode     anthropic",
            // The base machine has no sqlite3 for the app's sign-out to clear it.
            gone_by: Gone::Shell("rm ~/.local/share/opencode/opencode.db"),
        },
        Case {
            what: "antigravity, its token file",
            write: put(&format!("~/{agy}/antigravity-oauth-token"), &google),
            told: "antigravity  signed in",
            gone_by: Gone::Shell("rm ~/.gemini/antigravity-cli/antigravity-oauth-token"),
        },
        Case {
            what: "antigravity, its unified login",
            write: put(&format!("~/{agy}/antigravity-oauth-token-unified"), &google)
                + &format!(": > ~/{agy}/antigravity-oauth-token-unified-session\n"),
            told: "antigravity  signed in",
            gone_by: Gone::SignOut("antigravity"),
        },
    ]
}

fn cases() -> Vec<Case> {
    let mut all = account_cases();
    all.extend(file_cases());
    all
}

#[test]
#[ignore = "boots a VM; run with cargo xtask vm-test"]
fn every_harness_s_own_sign_in_files_read_as_signed_in_and_their_removal_as_signed_out() {
    let _one = one_vm();
    let e = Anclav::new("Accounts Every", ID, &[]);
    e.ok(&["start", ID]);
    let accounts = || e.ok(&["harness", "accounts", ID]);
    assert_eq!(accounts().trim(), "", "nothing signed in");
    for case in cases() {
        e.ok(&["ssh", ID, &case.write]);
        let told = accounts();
        assert_eq!(told.trim(), case.told, "{}", case.what);
        assert!(!told.contains("NEVER"), "{}: {told}", case.what);
        match case.gone_by {
            Gone::SignOut(harness) => {
                e.ok(&["harness", "sign-out", ID, harness]);
            }
            Gone::Shell(lines) => {
                e.ok(&["ssh", ID, lines]);
            }
        }
        assert_eq!(accounts().trim(), "", "{}: signed out", case.what);
    }
    // The app's sign-outs left the tools' settings and took only their sign-ins.
    let claude = e.ok(&[
        "ssh",
        ID,
        "cat ~/.claude.json; echo; cat ~/.claude/.credentials.json",
    ]);
    assert!(
        claude.contains("numStartups") && claude.contains("MCP-STAYS"),
        "{claude}"
    );
    for gone in ["oauthAccount", "primaryApiKey", "claudeAiOauth", "NEVER"] {
        assert!(!claude.contains(gone), "{gone} left: {claude}");
    }
    let copilot = e.ok(&["ssh", ID, "cat ~/.copilot/config.json"]);
    assert!(
        copilot.contains("banner") && !copilot.contains("chris-gh") && !copilot.contains("NEVER"),
        "{copilot}"
    );
    let listed = e.ok(&[
        "ssh",
        ID,
        "ls -A ~/.codex ~/work-codex ~/.config/cursor ~/.kimi-code/credentials ~/.gemini/antigravity-cli",
    ]);
    let names: Vec<&str> = listed.lines().map(str::trim).collect();
    assert!(names.contains(&"cli-config.json"), "{listed}");
    assert!(
        names.contains(&"antigravity-oauth-token-unified-session"),
        "it picks a login, it holds none: {listed}"
    );
    for gone in [
        "auth.json",
        "kimi-code.json",
        "antigravity-oauth-token",
        "antigravity-oauth-token-unified",
    ] {
        assert!(!names.contains(&gone), "{gone} left: {listed}");
    }
    e.ok(&["stop", ID]);
}
