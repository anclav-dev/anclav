use super::*;

#[test]
fn strips_multiline_and_unclosed_pem_private_keys_and_query_secrets() {
    let (b, e) = ("-----BEGIN ", "-----END ");
    let pem = format!(
        "before\n{b}OPENSSH PRIVATE KEY-----\nline1Secret\nline2Secret\n{e}OPENSSH PRIVATE KEY-----\n\
         {b}CERTIFICATE-----\nMIIBCert\n{e}CERTIFICATE-----\nafter"
    );
    let out = sanitize(&pem);
    assert!(
        !out.contains("line1Secret") && !out.contains("line2Secret"),
        "{out}"
    );
    assert!(
        out.contains("before\n<redacted>\n") && out.contains("MIIBCert") && out.ends_with("after"),
        "{out}"
    );
    let unclosed = format!("head\n{b}RSA PRIVATE KEY-----\ntruncated1\ntruncated2");
    assert_eq!(sanitize(&unclosed), "head\n<redacted>");

    let url = "https://api.example.com/v1?key=abc123&service_key=def456&token=tok7&secret=sec8&page=2";
    assert_eq!(
        sanitize(url),
        "https://api.example.com/v1?key=<redacted>&service_key=<redacted>&token=<redacted>&secret=<redacted>&page=2"
    );
    let tok = sanitize("using anclav-proxy-abc123/part:2. keep anclav-proxy- bare");
    assert!(!tok.contains("abc123") && !tok.contains("part:2"), "{tok}");
    assert!(
        tok.contains("<redacted>.") && tok.contains("anclav-proxy- bare"),
        "{tok}"
    );
}
