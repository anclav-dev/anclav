use serde_json::json;

use super::*;

const OWN: &str = "my-own-provider-key-1234";

fn r() -> Redactor {
    Redactor::new([OWN.to_owned(), "short".to_owned()])
}

#[test]
fn the_persons_own_keys_and_key_shapes_go_from_any_text() {
    let env = format!(
        "ANTHROPIC_API_KEY=sk-ant-api03-AbCdEf0123456789xyz\nOPENAI=sk-proj-0123456789abcdefghij\n\
         G=AIzaSyA0123456789abcdefghijklmno\nGH=ghp_0123456789abcdefghijABCD\n\
         PAT=github_pat_11ABCDEFG0123456789abcdef\nmine={OWN}\nAuthorization: Bearer eyJhbGciOi.payload.sig\n"
    );
    let clean = r().text(&env);
    for leaked in [
        "sk-ant-api03",
        "sk-proj-0123",
        "AIzaSy",
        "ghp_0123",
        "github_pat_11",
        OWN,
        "eyJhbGci",
    ] {
        assert!(!clean.contains(leaked), "{leaked} leaked: {clean}");
    }
    assert!(clean.contains("ANTHROPIC_API_KEY=[redacted]"), "{clean}");
    // Ordinary words stay; a short value of the person's is not looked for.
    let prose = "ask-me task-runner sk- short words, a bearer of news";
    assert_eq!(r().text(prose), prose);
}

#[test]
fn a_private_key_block_goes_whole_and_a_certificate_stays() {
    let text = "a\n-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXk\n-----END OPENSSH PRIVATE KEY-----\nz\n\
                -----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----";
    let clean = r().text(text);
    assert!(
        !clean.contains("b3BlbnNzaC1rZXk") && clean.contains("[redacted]"),
        "{clean}"
    );
    assert!(
        clean.contains("MIIB") && clean.starts_with("a\n") && clean.contains("\nz\n"),
        "{clean}"
    );
    let cut = r().text("x -----BEGIN RSA PRIVATE KEY-----\nMIIEow");
    assert_eq!(cut, "x [redacted]");
}

#[test]
fn json_loses_lists_under_secret_names_and_secrets_inside_strings() {
    let mut v = json!({
        "keys": ["sk-1", "sk-2"],
        "credentials": {"user": "u", "password": "p"},
        "x-authorization": "abc",
        "authorizationHeader": "abc",
        "jwt": "abc",
        "messages": [{"role": "user", "content": format!("my .env says KEY={OWN}")}],
        "max_tokens": 64,
        "auth": {"type": "oauth"},
    });
    r().json(&mut v);
    let s = v.to_string();
    for leaked in ["sk-1", "\"p\"", "abc", OWN] {
        assert!(!s.contains(leaked), "{leaked} leaked: {s}");
    }
    assert_eq!(v["max_tokens"], 64);
    // An object under a secret name keeps its shape, not its values.
    assert_eq!(v["auth"]["type"], REDACTED);
    assert_eq!(v["credentials"]["user"], REDACTED);
}

#[test]
fn headers_and_paths_lose_secrets_by_name_and_by_shape() {
    assert_eq!(r().header("Cookie", "a=b"), REDACTED);
    assert_eq!(r().header("x-custom", "Bearer abcdef123"), "Bearer [redacted]");
    assert_eq!(r().header("anthropic-ratelimit-tokens-remaining", "900"), "900");
    assert_eq!(
        r().path("/v1/x?api_key=sk-7&beta=1"),
        "/v1/x?api_key=[redacted]&beta=1"
    );
    assert_eq!(r().path(&format!("/v1/{OWN}/x")), "/v1/[redacted]/x");
}

/// Large bodies stay cheap: the scan is linear (run in release with `--ignored --nocapture`).
#[test]
#[ignore = "a measurement, not a check"]
fn measure_text_redaction() {
    let text = "word sk-no ".repeat(200_000);
    let t = std::time::Instant::now();
    let _ = std::hint::black_box(r().text(&text));
    eprintln!("{} MB in {:?}", text.len() >> 20, t.elapsed());
}

#[test]
fn an_object_under_a_secret_name_loses_every_value_and_keeps_its_shape() {
    let mut v = json!({"auth": {"type": "bearer", "value": "plain-secret", "inner": {"n": 7, "list": ["x"]}, "on": true}});
    r().json(&mut v);
    assert_eq!(
        v,
        json!({"auth": {"type": REDACTED, "value": REDACTED, "inner": {"n": REDACTED, "list": [REDACTED]}, "on": true}})
    );
}

#[test]
fn jwts_and_google_access_tokens_go_from_any_text() {
    let jwt = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0In0.dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
    let text = format!("t={jwt} g=ya29.a0AfH6SMBx0123456789abcdefgh end. ({jwt}.)");
    assert_eq!(r().text(&text), "t=[redacted] g=[redacted] end. ([redacted].)");
    // Prose that starts the same is not a token.
    let prose = "eyJustWord. ya29. eyJhbGciOiJIUzI1NiJ9 alone";
    assert_eq!(r().text(prose), prose);
}

#[test]
fn github_copilot_oauth_tokens_are_redacted_while_short_prefixes_stay() {
    let text = "o=gho_0123456789abcdefghij u=ghu_0123456789abcdefghij \
                s=ghs_0123456789abcdefghij r=ghr_0123456789abcdefghij";
    assert_eq!(
        r().text(text),
        "o=[redacted] u=[redacted] s=[redacted] r=[redacted]"
    );
    let short = "gho_short ghu_12345 ghs_abc ghr_xyz";
    assert_eq!(r().text(short), short);
}

#[test]
fn secrets_in_json_object_keys_and_nested_secret_objects_are_redacted() {
    let mut v = json!({
        OWN: "",
        "auth": {
            OWN: "nested-val"
        }
    });
    r().json(&mut v);
    let dumped = serde_json::to_string(&v).unwrap();
    assert!(!dumped.contains(OWN), "{dumped}");
    assert_eq!(v["[redacted]"], REDACTED);
    assert_eq!(v["auth"]["[redacted]"], REDACTED);
}
