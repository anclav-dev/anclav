use super::*;

#[test]
fn redacts_api_keys_and_auth_headers() {
    let cases = [
        (
            "Authorization: Bearer sk-ant-api03-secretvalue12345",
            "sk-ant-api03-secretvalue12345",
        ),
        ("Authorization: Basic dXNlcjpwYXNz", "dXNlcjpwYXNz"),
        ("Proxy-Authorization: Basic cHJveHk6cGFzcw==", "cHJveHk6cGFzcw=="),
        (
            "Bearer eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9",
            "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9",
        ),
        ("x-api-key: sk-ant-1234567890abcdef", "sk-ant-1234567890abcdef"),
        ("x-api-key=sk-proj-abcdef1234567890", "sk-proj-abcdef1234567890"),
        ("api_key=my_super_secret_key", "my_super_secret_key"),
        ("token=ghp_1234567890abcdef123456", "ghp_1234567890abcdef123456"),
        ("Found key sk-live1234567890abcd in env", "sk-live1234567890abcd"),
        (
            "Found key sk-ant-api03-999999999999 in env",
            "sk-ant-api03-999999999999",
        ),
        (
            "https://api.example.com/v1?api_key=topsecret&token=tok123",
            "topsecret",
        ),
        (
            "https://api.example.com/v1?api_key=topsecret&token=tok123",
            "tok123",
        ),
        ("OPENAI=sk-proj-abc1234567890xyz", "sk-proj-abc1234567890xyz"),
        (
            "{\"k\":\"sk-ant-api03-wrappedsecret999\"}",
            "sk-ant-api03-wrappedsecret999",
        ),
        (
            "https://host/p?k=AIzaSyDummyGoogleKey1234",
            "AIzaSyDummyGoogleKey1234",
        ),
        ("env:api_key=nestedSecret9876", "nestedSecret9876"),
        ("hdr:x-api-key=nestedHeaderSecret", "nestedHeaderSecret"),
        ("\"Bearer eyJhbGciOiJIUzI1NiJ9\"", "eyJhbGciOiJIUzI1NiJ9"),
        ("header=\"Bearer eyJquotedBearer123\"", "eyJquotedBearer123"),
        ("auth=Basic dXNlcjpzZWNyZXQ=", "dXNlcjpzZWNyZXQ="),
    ];
    for (input, secret) in cases {
        let out = sanitize(input);
        assert!(
            !out.contains(secret),
            "leaked {secret:?} in {out:?} from {input:?}"
        );
        assert!(out.contains("<redacted>"), "missing marker in {out:?}");
    }
}

#[test]
fn redacts_passwords_cookies_totp_and_wireguard_keys() {
    let input = "\
password=hunter2
passwd: s3cr3tPassword
{\"password\": \"json-secret-pw\", \"totpSecret\": \"JBSWY3DPEHPK3PXP\"}
Cookie: session_id=abc123; cf_clearance=xyz789
Set-Cookie: sid=topsecret; HttpOnly; Secure
otpauth://totp/Example:user?secret=NBSWY3DPEB3W64TMMQ&issuer=Example
PrivateKey = cGxhaW50ZXh0d2lyZWd1YXJkcHJpdmF0ZWtleQ==
PresharedKey = cHJlc2hhcmVka2V5d2lyZWd1YXJkMTIzNDU2Nzg=
PrivateKey=inlinewgkey1234567890
";
    let out = sanitize(input);
    for forbidden in [
        "hunter2",
        "s3cr3tPassword",
        "json-secret-pw",
        "JBSWY3DPEHPK3PXP",
        "abc123",
        "xyz789",
        "topsecret",
        "NBSWY3DPEB3W64TMMQ",
        "cGxhaW50ZXh0d2lyZWd1YXJkcHJpdmF0ZWtleQ==",
        "cHJlc2hhcmVka2V5d2lyZWd1YXJkMTIzNDU2Nzg=",
        "inlinewgkey1234567890",
    ] {
        assert!(!out.contains(forbidden), "leaked {forbidden:?} in:\n{out}");
    }
}

#[test]
fn redacts_proxy_credentials_and_preserves_host() {
    assert_eq!(
        redact_proxy_url("http://alice:s3cret@proxy.example.com:8080"),
        "http://<redacted>@proxy.example.com:8080"
    );
    assert_eq!(
        redact_proxy_url("socks5://bob:p@ssword@10.0.0.5:1080/path"),
        "socks5://<redacted>@10.0.0.5:1080/path"
    );
    let bare = sanitize("proxy=alice:hunter2@proxy.local:3128");
    assert!(!bare.contains("alice") && !bare.contains("hunter2"), "{bare}");
    assert!(bare.contains("@proxy.local:3128"), "{bare}");

    let tuple = sanitize("proxy.local:1080:myuser:mypass");
    assert!(!tuple.contains("myuser") && !tuple.contains("mypass"), "{tuple}");
    assert_eq!(tuple, "proxy.local:1080:<redacted>");
}

#[test]
fn redacts_home_directory_usernames_and_is_idempotent() {
    let input = "path=/Users/bob/Library/Application Support/Anclav and /home/alice/.ssh/config";
    let out = sanitize(input);
    assert_eq!(
        out,
        "path=/Users/<user>/Library/Application Support/Anclav and /home/<user>/.ssh/config"
    );
    assert!(!out.contains("bob") && !out.contains("alice"), "{out}");
    assert_eq!(sanitize(&out), out, "sanitization must be idempotent");

    let ci = sanitize("apfs=/users/alice/doc upper=/USERS/BOB/cfg linux=/Home/carol/app");
    assert_eq!(
        ci,
        "apfs=/users/<user>/doc upper=/USERS/<user>/cfg linux=/Home/<user>/app"
    );
    assert!(
        !ci.contains("alice") && !ci.contains("BOB") && !ci.contains("carol"),
        "{ci}"
    );
}

#[test]
fn redacts_public_ipv4_and_ipv6_while_preserving_private_ips_and_versions() {
    let input = "\
kernel Linux 6.15.0, tauri 2.12.5, macOS 15.3.1, version v1.2.3.4
local 127.0.0.1, guest 10.0.2.15, lan 192.168.1.42, corp 172.16.8.9, ll 169.254.1.2, any 0.0.0.0
loopback ::1, ula fd12:3456:789a::1, link fe80::1
public4 203.0.113.45:443 and 8.8.8.8 and 198.51.100.7
public6 2001:4860:4860::8888 and [2606:4700::1111]:443
timestamp 14:25:36 mac aa:bb:cc:dd:ee:ff
";
    let out = sanitize(input);
    // Preserved values:
    for kept in [
        "6.15.0",
        "2.12.5",
        "15.3.1",
        "v1.2.3.4",
        "127.0.0.1",
        "10.0.2.15",
        "192.168.1.42",
        "172.16.8.9",
        "169.254.1.2",
        "0.0.0.0",
        "::1",
        "fd12:3456:789a::1",
        "fe80::1",
        "14:25:36",
        "aa:bb:cc:dd:ee:ff",
    ] {
        assert!(out.contains(kept), "expected {kept:?} to remain in:\n{out}");
    }
    // Redacted public IPs:
    for leaked in [
        "203.0.113.45",
        "8.8.8.8",
        "198.51.100.7",
        "2001:4860:4860::8888",
        "2606:4700::1111",
    ] {
        assert!(!out.contains(leaked), "leaked public IP {leaked:?} in:\n{out}");
    }
    assert!(out.contains("<ip>:443"), "port should stay readable:\n{out}");
    assert!(
        out.contains("[<ip>]:443"),
        "bracketed IPv6 port should stay readable:\n{out}"
    );

    let punct = sanitize(
        "connect 2001:4860:4860::8888: connection refused; peer 2001:4860:4860::8844. v4 203.0.113.45. keep 1.2.3.4.5",
    );
    assert!(
        punct.contains("connect <ip>: connection refused"),
        "ipv6 + trailing colon:\n{punct}"
    );
    assert!(punct.contains("peer <ip>."), "ipv6 + trailing period:\n{punct}");
    assert!(punct.contains("v4 <ip>."), "ipv4 + trailing period:\n{punct}");
    assert!(
        punct.contains("keep 1.2.3.4.5"),
        "5-part dotted token kept:\n{punct}"
    );
    for leaked in ["2001:4860:4860::8888", "2001:4860:4860::8844", "203.0.113.45"] {
        assert!(!punct.contains(leaked), "leaked {leaked} in:\n{punct}");
    }
}

#[test]
fn redacts_ipv4_mapped_public_ipv6_but_keeps_private_mapped() {
    let out = sanitize("mapped-pub ::ffff:203.0.113.9 mapped-priv ::ffff:127.0.0.1");
    assert!(!out.contains("203.0.113.9"), "{out}");
    assert!(out.contains("::ffff:127.0.0.1"), "{out}");
}

#[test]
fn redacts_compound_assignments_json_numbers_query_prefixes_and_fragments() {
    let exact = [
        ("user=alice;password=hunter2", "user=alice;password=<redacted>"),
        ("password=hunter2;user=alice", "password=<redacted>;user=alice"),
        (
            "password=hunter2;api_key=secret999",
            "password=<redacted>;api_key=<redacted>",
        ),
        (
            "host=10.0.0.1,api_key=secret999",
            "host=10.0.0.1,api_key=<redacted>",
        ),
        ("{\"id\":1,\"totp\":482910}", "{\"id\":1,\"totp\":<redacted>}"),
        ("{\"id\":1,\"totp\": 482910}", "{\"id\":1,\"totp\": <redacted>}"),
        ("password=secret123?foo=1", "password=<redacted>?foo=1"),
        (
            "https://host/cb#access_token=tok123",
            "https://host/cb#access_token=<redacted>",
        ),
        (
            "https://host/cb?a=1#access_token=tok123&refresh_token=ref456",
            "https://host/cb?a=1#access_token=<redacted>&refresh_token=<redacted>",
        ),
        ("PrivateKey=cGxhaW50ZXh0/d2lyZWd1YXJk==", "PrivateKey=<redacted>"),
    ];
    for (input, expected) in exact {
        let out = sanitize(input);
        assert_eq!(out, expected, "input={input:?}");
        assert_eq!(sanitize(&out), out, "must be idempotent for {input:?}");
    }
}

#[test]
fn redacts_extended_secret_keys_oauth_prefixes_aws_keys_and_standalone_jwts() {
    let jwt = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJV_adQssw5c";
    let cases = [
        ("passphrase=my-vault-passphrase", "my-vault-passphrase"),
        ("credential=cred_val_123", "cred_val_123"),
        ("credentials=creds_blob_456", "creds_blob_456"),
        ("signing_key=sign_secret_789", "sign_secret_789"),
        ("encryption-key=enc_secret_000", "enc_secret_000"),
        ("ssh_key=ssh_secret_111", "ssh_secret_111"),
        ("tok ghu_1234567890abcdef end", "ghu_1234567890abcdef"),
        ("tok ghs_1234567890abcdef end", "ghs_1234567890abcdef"),
        ("tok ghr_1234567890abcdef end", "ghr_1234567890abcdef"),
        ("tok glpat-1234567890abcdef end", "glpat-1234567890abcdef"),
        ("tok gsk_1234567890abcdef end", "gsk_1234567890abcdef"),
        ("tok xai-1234567890abcdef end", "xai-1234567890abcdef"),
        ("tok hf_1234567890abcdef end", "hf_1234567890abcdef"),
        ("aws AKIAIOSFODNN7EXAMPLE end", "AKIAIOSFODNN7EXAMPLE"),
        ("aws ASIAIOSFODNN7EXAMPLE end", "ASIAIOSFODNN7EXAMPLE"),
        (
            "jwt=eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.sig123",
            "eyJhbGciOiJIUzI1NiJ9",
        ),
    ];
    for (input, secret) in cases {
        let out = sanitize(input);
        assert!(!out.contains(secret), "leaked {secret:?} in {out:?}");
        assert!(out.contains("<redacted>"), "missing marker in {out:?}");
    }

    let jwt_line = format!("received {jwt}.");
    let jwt_out = sanitize(&jwt_line);
    assert_eq!(jwt_out, "received <redacted>.");

    // Non-secret tokens that resemble prefixes must remain intact.
    let benign = "region=asia-northeast1 host=asia.example.com volcano=eyjafjallajokull";
    assert_eq!(sanitize(benign), benign);
}

#[test]
fn redacts_unbracketed_full_ipv6_with_port_while_keeping_private() {
    let line =
        "peer 2001:4860:4860:0000:0000:0000:0000:8888:443 local fd12:3456:789a:0000:0000:0000:0000:0001:443";
    let out = sanitize(line);
    assert_eq!(
        out,
        "peer <ip>:443 local fd12:3456:789a:0000:0000:0000:0000:0001:443"
    );
}

#[test]
fn host_build_lines_are_left_out_whole() {
    let out = sanitize("anclav-vmm: host-build: ran xcodebuild (full)\nanclav-vmm: ready\n");
    assert_eq!(
        out,
        "anclav-vmm: host-build: (left out of diagnostics)\nanclav-vmm: ready\n"
    );
    assert!(!sanitize("x host-build question ghp_abc: found").contains("ghp_abc"));
}
