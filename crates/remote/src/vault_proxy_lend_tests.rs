//! The vault proxy lends a key to the model endpoints only (ADR 0032).

use std::io::{Read, Write};
use std::net::TcpListener;
use std::os::unix::net::UnixStream;

use anclav_domain::SecretVar;

use super::VaultProxyHandle;
use crate::vault_dial::{Upstream, Upstreams};

#[test]
fn account_endpoints_are_refused_without_asking_the_provider() {
    let upstream = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = upstream.local_addr().unwrap().port();
    upstream.set_nonblocking(true).unwrap();
    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let sock = dir.path().join("vault-proxy-lent.sock");
    let at = |port| Upstream {
        host: "127.0.0.1".into(),
        port,
        tls: false,
    };
    let upstreams = Upstreams {
        anthropic: at(port),
        openai: at(port),
    };
    let secrets = [
        ("ANTHROPIC_API_KEY", "sk-ant-lent"),
        ("OPENAI_API_KEY", "sk-oai-lent"),
    ]
    .map(|(n, v)| SecretVar {
        name: n.into(),
        value: anclav_domain::SecretValue::try_from(v.to_owned()).unwrap(),
    });
    let handle = VaultProxyHandle::start_with_upstreams(sock.clone(), &secrets, upstreams).unwrap();
    for (line, auth) in [
        ("GET /openai/v1/files", "Authorization: Bearer"),
        ("GET /openai/v1/files/file_1/content", "Authorization: Bearer"),
        ("DELETE /anthropic/v1/files/x", "x-api-key:"),
        ("GET /anthropic/v1/messages/batches", "x-api-key:"),
    ] {
        let mut client = UnixStream::connect(&sock).unwrap();
        let req = format!(
            "{line} HTTP/1.1\r\nHost: 127.0.0.1\r\n{auth} anclav-proxy-{}\r\nContent-Length: 0\r\n\r\n",
            handle.token()
        );
        client.write_all(req.as_bytes()).unwrap();
        let mut resp = String::new();
        client.read_to_string(&mut resp).unwrap();
        assert!(resp.starts_with("HTTP/1.1 403 "), "{line}: {resp}");
    }
    assert_eq!(
        upstream.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock,
        "a refused endpoint never reaches the provider"
    );
    assert!(handle.journal_rows(0).is_empty());
}
