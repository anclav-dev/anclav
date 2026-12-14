//! The agents' request journal in a real machine (part of the `vm` test binary,
//! ADR 0025): a Claude Code-like streamed request made with curl, which trusts
//! the machine's authority, reaches a fake `api.anthropic.com` on this computer
//! through the test SOCKS exit; the journal lists it with its model and tokens,
//! and no key anywhere.

use std::net::TcpStream;
use std::sync::atomic::{AtomicU16, Ordering};

use super::{Anclav, one_vm, support};

const KEY: &str = "sk-ant-api03-journal-vm-test-4242";
const HOST: &str = "api.anthropic.com";
static PROVIDER_PORT: AtomicU16 = AtomicU16::new(0);

fn to_provider(host: &str, port: u16) -> std::io::Result<TcpStream> {
    if host == HOST && port == 443 {
        TcpStream::connect(("127.0.0.1", PROVIDER_PORT.load(Ordering::Relaxed)))
    } else {
        Err(std::io::ErrorKind::ConnectionRefused.into())
    }
}

/// A streamed Anthropic answer, chunked as the API sends it.
fn answer() -> Vec<u8> {
    let events = [
        r#"event: message_start
data: {"type":"message_start","message":{"id":"m","model":"claude-opus-5","role":"assistant","content":[],"usage":{"input_tokens":21,"cache_read_input_tokens":3000,"cache_creation_input_tokens":40,"output_tokens":1}}}

"#,
        r#"event: content_block_start
data: {"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}

"#,
        r#"event: content_block_delta
data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"hello from the fake"}}

"#,
        r#"event: message_delta
data: {"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":7}}

"#,
        "event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n",
    ];
    let mut a =
        b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ntransfer-encoding: chunked\r\n\r\n".to_vec();
    for e in events {
        a.extend_from_slice(format!("{:x}\r\n{e}\r\n", e.len()).as_bytes());
    }
    a.extend_from_slice(b"0\r\n\r\n");
    a
}

const REQUEST: &str = r#"
curl -sS --fail -m 30 -o /tmp/answer https://api.anthropic.com/v1/messages \
  -A 'claude-cli/2.1.337 (external, cli)' -H "x-api-key: $JOURNAL_KEY" \
  -H 'anthropic-version: 2023-06-01' -H 'content-type: application/json' \
  -d '{"model":"claude-opus-5","max_tokens":64,"stream":true,"messages":[{"role":"user","content":"hi"}]}' \
  2>/tmp/curl.err; echo "curl=$? $(tr '\n' ' ' </tmp/curl.err)"
echo "stops=$(grep -c "^event: message_stop" /tmp/answer)"
echo "node_roots=${NODE_EXTRA_CA_CERTS:-unset}"
echo "codex_roots=${CODEX_CA_CERTIFICATE:-unset}"
echo "bundled=$(grep -c "$(sed -n 2p /run/tls/ca.pem)" /etc/ssl/certs/ca-certificates.crt)"
echo "named=$(grep -ciE 'anclav|enclave' /run/tls/ca.pem)"
"#;

#[test]
#[ignore = "boots a VM; run with cargo xtask vm-test"]
fn a_streamed_request_through_the_authority_is_journaled_with_its_tokens_and_no_key() {
    let _one = one_vm();
    let (port, cert) = anclav_net::test_peer::provider::provider(HOST, answer()).unwrap();
    PROVIDER_PORT.store(port, Ordering::Relaxed);
    let proxy = support::socks5_to("tester", "pw-journal", to_provider);
    let e = Anclav::new("Journal Test", "journal-test", &[]);
    std::fs::write(e.data().join("test-upstream-ca.pem"), cert).unwrap();
    let file = e.home.path().join("proxy-password");
    std::fs::write(&file, "pw-journal").unwrap();
    let exit = format!("socks5://tester@127.0.0.1:{}", proxy.port);
    e.ok(&[
        "set",
        "journal-test",
        "--exit",
        &exit,
        "--password-file",
        file.to_str().unwrap(),
    ]);
    e.ok(&["journal", "journal-test", "--set", "keep"]);
    e.ok(&["start", "journal-test"]);

    let script = format!("export JOURNAL_KEY={KEY}\n{REQUEST}");
    let got = support::facts(&e.ok(&["ssh", "journal-test", &script]));
    assert_eq!(
        got["stops"],
        "1",
        "the answer came through whole: {got:?}\n{}",
        e.net_log()
    );
    assert_eq!(got["node_roots"], "/run/tls/ca.pem", "{got:?}");
    assert_eq!(
        got["codex_roots"], "/etc/ssl/certs/ca-certificates.crt",
        "{got:?}"
    );
    assert_eq!(got["bundled"], "1", "{got:?}");
    assert_eq!(got["named"], "0", "{got:?}");
    assert!(proxy.seen.all().iter().any(|s| s == "api.anthropic.com:443"));

    let listed = e.ok(&["journal", "journal-test"]);
    let line = listed
        .lines()
        .find(|l| l.contains("/v1/messages"))
        .unwrap_or_default();
    assert!(!line.is_empty(), "no request in the journal:\n{listed}");
    for want in [
        "Claude Code",
        "Anthropic",
        "claude-opus-5",
        "in=21",
        "out=7",
        "cache_read=3000",
        "Done",
        "200",
    ] {
        assert!(line.contains(want), "{want} missing: {line}");
    }
    let id = line.split_whitespace().next().unwrap();
    let entry = e.ok(&["journal", "journal-test", "--entry", id]);
    assert!(
        entry.contains("hello from the fake") && entry.contains("[redacted]"),
        "{entry}"
    );
    assert!(!listed.contains(KEY) && !entry.contains(KEY));

    // Kept: readable once the machine stopped, and in no file with its key.
    e.ok(&["stop", "journal-test"]);
    assert!(e.ok(&["journal", "journal-test"]).contains("claude-opus-5"));
    e.no_file_holds(KEY);
    e.ok(&["journal", "journal-test", "--clear"]);
    assert!(!e.ok(&["journal", "journal-test"]).contains("claude-opus-5"));
}
