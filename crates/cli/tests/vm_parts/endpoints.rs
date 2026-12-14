//! Own models in a real machine (part of the `vm` test binary, ADR 0016): an
//! OpenAI-compatible endpoint on a tiny https server that the test SOCKS exit
//! leads to, and a server on this computer's loopback through its local route.
//! The machine fetches both model lists; the files of `OpenCode` and Codex name them
//! with the key's variable; the key is in the sessions and in no file.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex};

use super::{Anclav, one_vm, support};

const KEY: &str = "sk-endpoint-vm-test-7777";
const LOCAL_KEY: &str = "sk-local-vm-test-8888";
/// The https server's port on the host, which the test exit leads
/// `models.example:443` to.
static TLS_PORT: AtomicU16 = AtomicU16::new(0);

fn to_models(host: &str, port: u16) -> std::io::Result<TcpStream> {
    if host == "models.example" && port == 443 {
        TcpStream::connect(("127.0.0.1", TLS_PORT.load(Ordering::Relaxed)))
    } else {
        Err(std::io::ErrorKind::ConnectionRefused.into())
    }
}

/// `openssl s_server` with a self-signed certificate for `models.example`,
/// serving the response in `v1/models` of a folder; ended when dropped.
struct TlsServer {
    child: Child,
    cert: String,
    _dir: tempfile::TempDir,
}

impl Drop for TlsServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn tls_server() -> TlsServer {
    let dir = tempfile::tempdir().unwrap();
    let ok = Command::new("openssl")
        .args(["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1"])
        .args([
            "-keyout",
            "key.pem",
            "-out",
            "cert.pem",
            "-subj",
            "/CN=models.example",
        ])
        .args(["-addext", "subjectAltName=DNS:models.example"])
        .current_dir(dir.path())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(ok.success(), "openssl req");
    std::fs::create_dir_all(dir.path().join("www/v1")).unwrap();
    // A whole response (`-HTTP`): with its length, curl reads to its end and
    // does not mind that s_server closes without TLS's goodbye.
    let body = r#"{"data":[{"id":"tiny-1"},{"id":"tiny-2"}]}"#;
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    std::fs::write(dir.path().join("www/v1/models"), response).unwrap();
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let child = Command::new("openssl")
        .args(["s_server", "-quiet", "-HTTP", "-accept", &port.to_string()])
        .args(["-cert", "../cert.pem", "-key", "../key.pem"])
        .current_dir(dir.path().join("www"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    TLS_PORT.store(port, Ordering::Relaxed);
    let cert = std::fs::read_to_string(dir.path().join("cert.pem")).unwrap();
    TlsServer {
        child,
        cert,
        _dir: dir,
    }
}

/// An OpenAI-compatible stub on the host's loopback: its model list, and the
/// authorization each request carried.
fn local_stub() -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let said = Arc::clone(&seen);
    std::thread::spawn(move || {
        for mut c in listener.incoming().flatten() {
            let mut lines = BufReader::new(c.try_clone().unwrap()).lines();
            let request = lines.next().and_then(Result::ok).unwrap_or_default();
            for line in lines.map_while(Result::ok).take_while(|l| !l.is_empty()) {
                if let Some(auth) = line.strip_prefix("Authorization: ") {
                    said.lock().unwrap().push(auth.to_owned());
                }
            }
            let body = r#"{"object":"list","data":[{"id":"local-1"}]}"#;
            let status = if request.starts_with("GET /v1/models ") {
                "200 OK"
            } else {
                "404 Not Found"
            };
            let _ = write!(
                c,
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    (port, seen)
}

/// The test's own certificate authority in the machine, as a company's would be.
fn trust(e: &Anclav, cert: &str) {
    let script = format!(
        "printf '%s' '{cert}' | sudo -n tee /usr/local/share/ca-certificates/models-test.crt >/dev/null \
         && sudo -n update-ca-certificates >/dev/null 2>&1; echo trusted=$?"
    );
    assert!(e.ok(&["ssh", "models-test", &script]).contains("trusted=0"));
}

/// `name=value` lines from the machine.
const INSIDE: &str = r#"
echo "opencode=$(tr -d ' \n' < /etc/opencode/opencode.json)"
echo "codex=$(tr '\n' ' ' < /etc/codex/config.toml)"
echo "key=${TINY_API_KEY:-unset}"
echo "local_key=${LM_API_KEY:-unset}"
echo "on_disk=$(sudo -n grep -rIl -e sk-endpoint-vm-test -e sk-local-vm-test /etc /home /opt /root /var/log /tmp 2>/dev/null | head -1)"
"#;

fn facts(text: &str) -> std::collections::BTreeMap<String, String> {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.to_owned(), v.trim().to_owned()))
        .collect()
}

#[test]
#[ignore = "boots a VM; run with cargo xtask vm-test"]
fn own_models_reach_the_harnesses_by_name_and_their_keys_only_the_sessions() {
    let _one = one_vm();
    let tls = tls_server();
    let (stub_port, stub_seen) = local_stub();
    let proxy = support::socks5_to("tester", "pw-models", to_models);
    let e = Anclav::new("Models Test", "models-test", &[]);
    let file = e.home.path().join("proxy-password");
    std::fs::write(&file, "pw-models").unwrap();
    let exit = format!("socks5://tester@127.0.0.1:{}", proxy.port);
    e.ok(&[
        "set",
        "models-test",
        "--exit",
        &exit,
        "--password-file",
        file.to_str().unwrap(),
    ]);
    e.ok(&["start", "models-test"]);
    trust(&e, &tls.cert);

    e.ok_with_input(
        &[
            "provider",
            "endpoint",
            "add",
            "models-test",
            "tiny",
            "--kind",
            "openai-compatible",
            "--url",
            "https://models.example/v1",
            "--model",
            "tiny-1",
        ],
        &format!("{KEY}\n"),
    );
    let local_url = format!("http://127.0.0.1:{stub_port}/v1");
    e.ok_with_input(
        &[
            "provider",
            "endpoint",
            "add",
            "models-test",
            "lm",
            "--kind",
            "local",
            "--url",
            &local_url,
        ],
        &format!("{LOCAL_KEY}\n"),
    );
    let profile = std::fs::read_to_string(e.data().join("profiles/models-test/profile.json")).unwrap();
    assert!(
        profile.contains("models.example") && !profile.contains(KEY),
        "{profile}"
    );

    // Both lists come through the machine: one through the exit, one through
    // its local route, each with its key.
    let fetched = e.ok(&["provider", "endpoint", "models", "models-test", "tiny", "--fetch"]);
    assert!(
        fetched.contains("tiny-1") && fetched.contains("tiny-2"),
        "{fetched}"
    );
    assert!(proxy.seen.all().iter().any(|s| s == "models.example:443"));
    let local = e.ok(&["provider", "endpoint", "models", "models-test", "lm", "--fetch"]);
    assert!(local.contains("local-1"), "{local}");
    assert_eq!(*stub_seen.lock().unwrap(), [format!("Bearer {LOCAL_KEY}")]);
    let listed = e.ok(&["provider", "endpoint", "list", "models-test"]);
    assert!(
        listed.contains(&format!("opens 127.0.0.1:{stub_port}")),
        "{listed}"
    );

    let got = facts(&e.ok(&["ssh", "models-test", INSIDE]));
    let opencode = &got["opencode"];
    assert!(
        opencode.contains(r#""tiny":{"env":["TINY_API_KEY"],"models":{"tiny-1":{}}"#),
        "{opencode}"
    );
    assert!(
        opencode.contains(r#""baseURL":"https://models.example/v1""#),
        "{opencode}"
    );
    assert!(
        opencode.contains(&format!(
            r#""baseURL":"http://lm.models.internal:{stub_port}/v1""#
        )),
        "{opencode}"
    );
    assert!(got["codex"].contains(r#"env_key = "TINY_API_KEY""#), "{got:?}");
    assert_eq!(got["key"], KEY, "{got:?}");
    assert_eq!(got["local_key"], LOCAL_KEY, "{got:?}");
    assert_eq!(got["on_disk"], "", "no file holds a key: {got:?}");

    // Removed: its files and its route go at once.
    e.ok(&["provider", "endpoint", "remove", "models-test", "lm"]);
    e.ok(&["provider", "endpoint", "remove", "models-test", "tiny"]);
    let gone = e.ok(&["ssh", "models-test", "ls /etc/opencode /etc/codex 2>&1; echo end"]);
    assert!(
        !gone.contains("opencode.json") && !gone.contains("config.toml"),
        "{gone}"
    );
    e.ok(&["stop", "models-test"]);
}
