use super::*;

/// Stands for a token in every fixture: it must never come out.
const TOKEN: &str = "sk-ant-oat01-SECRET-TOKEN-VALUE";

fn said(w: &Who) -> (Option<&str>, Option<&str>) {
    (
        w.who.as_ref().map(AccountText::as_str),
        w.plan.as_ref().map(AccountText::as_str),
    )
}

/// Nothing a parser returned carries the token.
fn clean(w: &Who) {
    let (who, plan) = said(w);
    for t in [who, plan].into_iter().flatten() {
        assert!(!t.contains("SECRET"), "{t}");
    }
}

/// base64url of `bytes`, no padding: a JWT's part.
fn b64(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

#[test]
fn claude_code_tells_the_email_and_the_plan_never_the_token() {
    let config = br#"{"numStartups":3,"projects":{"/home/u/x":{"history":[]}},
        "oauthAccount":{"accountUuid":"u-1","emailAddress":"chris@example.com",
        "organizationName":"Chris's Org","displayName":"Chris"},"userID":"abc"}"#;
    let credentials = format!(
        r#"{{"claudeAiOauth":{{"accessToken":"{TOKEN}","refreshToken":"{TOKEN}",
        "expiresAt":1,"scopes":["user:inference"],"subscriptionType":"max"}}}}"#
    );
    let w = claude(Some(config), Some(credentials.as_bytes()));
    assert_eq!(said(&w), (Some("chris@example.com"), Some("Max")));
    clean(&w);
    let name_only = br#"{"oauthAccount":{"displayName":"Chris"}}"#;
    assert_eq!(said(&claude(Some(name_only), Some(b"{}"))), (Some("Chris"), None));
    assert_eq!(
        said(&claude(None, Some(b"not json"))),
        (None, None),
        "just signed in"
    );
}

#[test]
fn codex_reads_the_id_tokens_claims_and_drops_the_rest() {
    let claims = br#"{"email":"chris@example.com","https://api.openai.com/auth":
        {"chatgpt_plan_type":"plus","chatgpt_account_id":"acc-1"},"exp":1}"#;
    let jwt = format!(
        "{}.{}.{}",
        b64(b"{\"alg\":\"RS256\"}"),
        b64(claims),
        b64(TOKEN.as_bytes())
    );
    let auth = format!(
        r#"{{"OPENAI_API_KEY":null,"tokens":{{"id_token":"{jwt}","access_token":"{TOKEN}",
        "refresh_token":"{TOKEN}","account_id":"acc-1"}},"last_refresh":"2026-12-01T00:00:00Z"}}"#
    );
    let w = codex(auth.as_bytes());
    assert_eq!(said(&w), (Some("chris@example.com"), Some("Plus")));
    clean(&w);
    let key = format!(r#"{{"OPENAI_API_KEY":"{TOKEN}","tokens":null}}"#);
    assert_eq!(said(&codex(key.as_bytes())), (None, None), "a key names no one");
    let broken = r#"{"tokens":{"id_token":"a.!!!.c"}}"#;
    assert_eq!(said(&codex(broken.as_bytes())), (None, None));
}

#[test]
fn copilot_is_signed_in_only_while_a_user_is_named() {
    let config = format!(
        r#"{{"banner":"never","trusted_folders":["/home/u"],
        "last_logged_in_user":{{"host":"https://github.com","login":"chris-gh"}},
        "logged_in_users":[{{"host":"https://github.com","login":"chris-gh"}}],
        "copilot_tokens":{{"https://github.com:chris-gh":"{TOKEN}"}}}}"#
    );
    let w = copilot(config.as_bytes()).unwrap();
    assert_eq!(said(&w), (Some("chris-gh"), None));
    clean(&w);
    let listed = br#"{"logged_in_users":[{"host":"https://github.com","login":"other"}]}"#;
    assert_eq!(said(&copilot(listed).unwrap()), (Some("other"), None));
    assert!(copilot(br#"{"banner":"never","logged_in_users":[]}"#).is_none());
    assert!(copilot(b"// not json").is_none());
}

#[test]
fn cursor_names_the_account_from_its_cli_config() {
    let config = br#"{"version":1,"permissions":{"allow":[]},
        "authInfo":{"email":"chris@example.com","displayName":"Chris","userId":7}}"#;
    assert_eq!(said(&cursor(Some(config))), (Some("chris@example.com"), None));
    assert_eq!(said(&cursor(None)), (None, None));
}

#[test]
fn opencode_names_the_providers_signed_in_to() {
    let auth = format!(
        r#"{{"anthropic":{{"type":"oauth","access":"{TOKEN}","refresh":"{TOKEN}","expires":1}},
        "openai":{{"type":"api","key":"{TOKEN}"}}}}"#
    );
    let w = opencode(auth.as_bytes()).unwrap();
    assert_eq!(said(&w), (Some("anthropic, openai"), None));
    clean(&w);
    assert!(opencode(b"{}").is_none());
}

#[test]
fn hidden_characters_from_a_file_never_pass() {
    let config = "{\"oauthAccount\":{\"emailAddress\":\"evil\u{202e}moc.x\",\"displayName\":\"Chris\"}}";
    assert_eq!(
        said(&claude(Some(config.as_bytes()), None)),
        (Some("Chris"), None)
    );
}

#[test]
fn claude_code_is_signed_in_by_a_token_or_the_console_s_key() {
    let with = format!(r#"{{"claudeAiOauth":{{"accessToken":"{TOKEN}","subscriptionType":"pro"}}}}"#);
    assert!(claude_has_token(with.as_bytes()));
    let refresh_only = format!(r#"{{"claudeAiOauth":{{"refreshToken":"{TOKEN}"}}}}"#);
    assert!(claude_has_token(refresh_only.as_bytes()));
    // Its logout can leave the plan without a token.
    assert!(!claude_has_token(
        br#"{"claudeAiOauth":{"subscriptionType":"max","accessToken":""}}"#
    ));
    assert!(!claude_has_token(b"{}") && !claude_has_token(b"nope"));
    let key = format!(r#"{{"primaryApiKey":"{TOKEN}","numStartups":2}}"#);
    assert!(claude_has_key(key.as_bytes()));
    assert!(!claude_has_key(
        br#"{"primaryApiKey":" ","oauthAccount":{"emailAddress":"a@b.c"}}"#
    ));
}

#[test]
fn codex_is_signed_in_by_any_credential_it_keeps() {
    let key = format!(r#"{{"OPENAI_API_KEY":"{TOKEN}","tokens":null,"last_refresh":null}}"#);
    assert!(codex_signed_in(key.as_bytes()));
    let tokens = format!(r#"{{"OPENAI_API_KEY":null,"tokens":{{"access_token":"{TOKEN}"}}}}"#);
    assert!(codex_signed_in(tokens.as_bytes()));
    let pat = format!(r#"{{"OPENAI_API_KEY":null,"personal_access_token":"{TOKEN}"}}"#);
    assert!(codex_signed_in(pat.as_bytes()));
    assert!(!codex_signed_in(
        br#"{"OPENAI_API_KEY":null,"tokens":null,"last_refresh":null}"#
    ));
    assert!(!codex_signed_in(br#"{"OPENAI_API_KEY":""}"#) && !codex_signed_in(b""));
}

#[test]
fn copilot_reads_either_spelling_and_comments() {
    let config = format!(
        "// written by copilot\n{{\"banner\":\"never\",\n  \"lastLoggedInUser\":{{\"host\":\"https://github.com\",\"login\":\"chris-gh\"}},\n  \"copilotTokens\":{{\"https://github.com:chris-gh\":\"{TOKEN}\"}},\n}}"
    );
    let w = copilot(config.as_bytes()).unwrap();
    assert_eq!(said(&w), (Some("chris-gh"), None));
    clean(&w);
    let listed = br#"{"loggedInUsers":[{"login":""},{"login":"other"}]}"#;
    assert_eq!(said(&copilot(listed).unwrap()), (Some("other"), None));
    assert!(copilot(br#"{"lastLoggedInUser":{"login":""}}"#).is_none());
    // A key of another shape is passed over, not the end of the read.
    let null_list = br#"{"loggedInUsers":null,"lastLoggedInUser":{"login":"me"}}"#;
    assert_eq!(said(&copilot(null_list).unwrap()), (Some("me"), None));
    let odd_entry = br#"{"lastLoggedInUser":"me","loggedInUsers":[1,{"login":"x"}]}"#;
    assert_eq!(said(&copilot(odd_entry).unwrap()), (Some("x"), None));
}

#[test]
fn cursor_is_signed_in_by_its_token_or_where_it_put_it() {
    let tokens = format!(r#"{{"accessToken":"{TOKEN}","refreshToken":"{TOKEN}"}}"#);
    assert!(cursor_signed_in(tokens.as_bytes()));
    assert!(cursor_signed_in(br#"{"storedIn":"os-secret-store"}"#));
    assert!(!cursor_signed_in(b"{}") && !cursor_signed_in(br#"{"accessToken":""}"#));
    assert!(!cursor_signed_in(b"garbage"));
}
