//! End to end with a real VM (`cargo xtask vm-test`: build/image, signed binaries).
#![allow(clippy::unwrap_used, reason = "test helpers fail the test on purpose")]

#[path = "vm_parts/accounts.rs"]
mod accounts;
#[path = "vm_parts/browser.rs"]
mod browser;
#[path = "vm_parts/browser_geometry.rs"]
mod browser_geometry;
#[path = "vm_parts/browser_install.rs"]
mod browser_install;
#[path = "vm_parts/browser_keeps.rs"]
mod browser_keeps;
#[path = "vm_parts/browser_old_disk.rs"]
mod browser_old_disk;
#[path = "vm_parts/browser_settings.rs"]
mod browser_settings;
#[path = "vm_parts/browser_systems.rs"]
mod browser_systems;
#[path = "vm_parts/device.rs"]
mod device;
#[path = "vm_parts/disk_space.rs"]
mod disk_space;
#[path = "vm_parts/endpoints.rs"]
mod endpoints;
#[path = "vm_parts/files.rs"]
mod files;
#[path = "vm_parts/harness.rs"]
mod harness;
#[path = "vm_parts/idle.rs"]
mod idle;
#[path = "vm_parts/journal.rs"]
mod journal;
#[path = "vm_parts/presets.rs"]
mod presets;
#[path = "vm_parts/processes.rs"]
mod processes;
mod support;
#[path = "vm_parts/sync.rs"]
mod sync;
#[path = "vm_parts/system_layer.rs"]
mod system_layer;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Mutex, MutexGuard, PoisonError};

use support::facts;

/// The tests of this file run in parallel threads; one VM at a time is enough load.
static ONE_VM: Mutex<()> = Mutex::new(());

fn one_vm() -> MutexGuard<'static, ()> {
    ONE_VM.lock().unwrap_or_else(PoisonError::into_inner)
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

struct Anclav {
    bin: PathBuf,
    home: tempfile::TempDir,
    id: &'static str,
}

impl Anclav {
    /// A fresh data directory with the image imported and profile `name` made
    /// (with `more` arguments to `new`).
    fn new(name: &str, id: &'static str, more: &[&str]) -> Self {
        let e = Self {
            // The test build (cargo xtask vm-test), which honours ANCLAV_VAULT=file.
            bin: root().join("target/vm-test/vmtest/anclav"),
            // Under /tmp: short enough for ssh's shared connection, as under
            // ~/Library (`$TMPDIR` is too long for its socket's path).
            home: tempfile::tempdir_in("/tmp").unwrap(),
            id,
        };
        e.ok(&["image-import", root().join("build/image").to_str().unwrap()]);
        e.ok(&[&["new", name], more].concat());
        e
    }

    /// [`Anclav::new`] with the browser installed in the profile (ADR 0018).
    fn with_browser(name: &str, id: &'static str, more: &[&str]) -> Self {
        let e = Self::new(name, id, more);
        e.ok(&["browser-set", id, "--enable"]);
        e
    }

    /// `ANCLAV_HOME`: with a space in the path, like the default
    /// ~/Library/Application Support.
    fn data(&self) -> PathBuf {
        self.home.path().join("App Support")
    }

    fn run(&self, args: &[&str]) -> Output {
        self.run_with(args, &[])
    }

    fn run_with(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        Command::new(&self.bin)
            .args(args)
            .env("ANCLAV_HOME", self.data())
            // Tests keep the exits' secrets in files, never in the Keychain.
            .env("ANCLAV_VAULT", "file")
            .envs(env.iter().copied())
            .output()
            .unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        let out = self.run(args);
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(
            out.status.success(),
            "anclav {args:?} failed:\n{text}\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        text
    }
}

impl Drop for Anclav {
    fn drop(&mut self) {
        let _ = self.run(&["stop", self.id]);
    }
}

/// Runs inside the guest; prints `name=result` lines. `{port}` is a port on the host
/// loopback where a proxy listens: the guest must not reach it through the gateway.
/// A refusal is a reset within a second, before the guest would send its SYN again.
const REFUSALS: &str = r#"
t() { curl -sS -m 1 -o /dev/null "$2" 2>/dev/null; echo "$1=$?"; }
t lan http://192.168.1.1/
t gateway http://10.0.2.2:{port}/
t metadata http://169.254.169.254/latest/meta-data/
curl -6 -sS -m 5 -o /dev/null https://example.com 2>/dev/null; echo "ipv6=$?"
echo "ipv6_addrs=$(ip -6 -o addr | wc -l)"
ping -c1 -W2 10.0.2.2 >/dev/null 2>&1; echo "ping_gateway=$?"
ping -c1 -W2 1.1.1.1 >/dev/null 2>&1; echo "ping_out=$?"
python3 - <<'PY'
import socket
query = bytes.fromhex("123401000001000000000000076578616d706c6503636f6d0000010001")
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
s.settimeout(3)
s.sendto(query, ("8.8.8.8", 53))
reply, _ = s.recvfrom(512)
print("dns_8888=" + ".".join(str(b) for b in reply[-4:]))
s.sendto(b"x", ("1.1.1.1", 443))
try:
    s.recvfrom(512)
    print("udp_443=answered")
except OSError:
    print("udp_443=none")
PY
"#;

const FETCH: &str = "curl -sS -m 30 -o /dev/null -w '%{http_code}' https://example.com";

impl Anclav {
    /// Both files of every machine's connection log.
    fn net_log(&self) -> String {
        let runs = std::fs::read_dir(self.data().join("run")).unwrap();
        runs.flatten()
            .flat_map(|d| ["net.log", "net-refused.log"].map(|f| d.path().join(f)))
            .map(|p| std::fs::read_to_string(p).unwrap_or_default())
            .collect()
    }

    /// Restarts the machine with another exit, its password passed as the person
    /// would (never on the command line); `show` never prints it.
    fn restart_with(&self, exit: &str, password: &str) {
        self.ok(&["stop", self.id]);
        let file = self.home.path().join("proxy-password");
        std::fs::write(&file, password).unwrap();
        let file = file.to_str().unwrap();
        let mut args = vec!["set", self.id, "--exit", exit];
        if !password.is_empty() {
            args.extend(["--password-file", file]);
        }
        let out = self.run_with(&args, &[]);
        let shown = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        assert!(password.is_empty() || !shown.contains(password), "{shown}");
        self.ok(&["start", self.id]);
        if !password.is_empty() {
            self.no_file_holds(password);
        }
    }

    /// Only the vault (files in tests, the Keychain otherwise) holds `secret`: not the
    /// profile, not the machine's spec or logs.
    fn no_file_holds(&self, secret: &str) {
        let dirs = ["profiles", "run"].map(|d| self.data().join(d));
        let mut files = Vec::new();
        for dir in dirs {
            // `run/` also holds a file of its own (`.metadata_never_index`).
            for sub in std::fs::read_dir(dir)
                .unwrap()
                .flatten()
                .filter(|e| e.path().is_dir())
            {
                files.extend(std::fs::read_dir(sub.path()).unwrap().flatten().map(|e| e.path()));
            }
        }
        for path in files
            .iter()
            .filter(|p| p.extension().is_some_and(|e| e == "json" || e == "log"))
        {
            let text = std::fs::read_to_string(path).unwrap_or_default();
            assert!(!text.contains(secret), "{} holds the secret", path.display());
        }
        assert!(files.iter().any(|p| p.ends_with("profile.json")));
    }

    /// What a test proxy saw: the machine's own lookup of where its exit is, then
    /// the guest's one request, both by the name the proxy resolves.
    fn one_named_request(seen: &[String]) {
        assert_eq!(seen, ["cloudflare.com:443", "example.com:443"]);
    }
}

#[test]
#[ignore = "boots a VM; run with cargo xtask vm-test"]
fn a_machine_reaches_the_internet_only_through_its_exit() {
    let _one = one_vm();
    let e = Anclav::new("Net Test", "net-test", &["--exit", "system"]);
    let socks = support::socks5("alice", "s3cret-socks");
    // base64 of "bob:s3cret-http"
    let http = support::http_connect("Ym9iOnMzY3JldC1odHRw");
    e.ok(&["start", "net-test"]);

    // The system exit: an ordinary network, no proxy variables.
    let out = e.ok(&["ssh", "net-test", &format!("env | grep -ci proxy; {FETCH}")]);
    assert_eq!(out.split_whitespace().collect::<Vec<_>>(), ["0", "200"], "{out}");

    let script = REFUSALS.replace("{port}", &socks.port.to_string());
    let f = facts(&e.ok(&["ssh", "net-test", &script]));
    for refused in ["lan", "gateway", "metadata"] {
        assert_eq!(f[refused], "7", "{refused} must be refused at once: {f:?}");
    }
    assert_ne!(f["ipv6"], "0", "{f:?}");
    assert_eq!(f["ipv6_addrs"], "0", "{f:?}");
    assert_eq!(f["ping_gateway"], "0", "{f:?}");
    assert_ne!(f["ping_out"], "0", "{f:?}");
    assert!(
        f["dns_8888"].starts_with("198.18."),
        "DNS to 8.8.8.8 must be ours: {f:?}"
    );
    assert_eq!(f["udp_443"], "none", "{f:?}");
    assert!(
        socks.seen.all().is_empty(),
        "the gateway reached the host loopback"
    );

    let log = e.net_log();
    assert!(
        log.contains(r#""dest":"example.com:443","event":"connect","exit":"system""#),
        "{log}"
    );
    assert!(
        log.contains(r#""dest":"169.254.169.254:80","event":"refuse""#),
        "{log}"
    );
    let probe = e.ok(&["probe", "net-test"]);
    assert!(probe.contains("No host value found"), "{probe}");
    assert!(probe.contains("default via 10.0.2.2"), "{probe}");

    // An exit changed while the machine runs: the old one stays until a restart,
    // and both start and list say so.
    e.ok(&["set", "net-test", "--exit", "none"]);
    assert!(e.ok(&["start", "net-test"]).contains("WARNING"));
    assert!(e.ok(&["list"]).contains("exit system"));

    // SOCKS5 with a login.
    let socks_url = format!("socks5://alice@127.0.0.1:{}", socks.port);
    e.restart_with(&socks_url, "s3cret-socks");
    assert_eq!(e.ok(&["ssh", "net-test", FETCH]), "200");
    Anclav::one_named_request(&socks.seen.all());

    // An HTTP proxy with basic auth.
    e.restart_with(&format!("http://bob@127.0.0.1:{}", http.port), "s3cret-http");
    assert_eq!(e.ok(&["ssh", "net-test", FETCH]), "200");
    Anclav::one_named_request(&http.seen.all());

    // No exit: nothing leaves.
    e.restart_with("none", "");
    let none = e.ok(&["ssh", "net-test", &format!("{FETCH}; echo \" rc=$?\"")]);
    assert!(none.contains("rc=7"), "{none}");
    // The refusal names the host the guest looked up, with a code the app words.
    let refused = e.net_log();
    assert!(
        refused.contains(r#""dest":"example.com:443""#) && refused.contains(r#""why":"noExit""#),
        "{refused}"
    );

    // An exit that is down: the guest gets a quick reset, the log says why.
    e.restart_with("socks5://127.0.0.1:1", "");
    let down = e.ok(&["ssh", "net-test", &format!("{FETCH}; echo \" rc=$?\"")]);
    assert!(down.contains("rc=7"), "{down}");
    let log = e.net_log();
    assert!(log.contains(r#""event":"fail""#), "{log}");
    assert!(log.contains(r#""why":"proxyUnreachable""#), "{log}");
    assert!(!log.contains("s3cret"), "{log}");

    e.ok(&["stop", "net-test"]);
    e.ok(&["rm", "net-test"]);
}

/// Runs inside the guest through the WireGuard test peer; `name=result` lines.
const THROUGH_THE_TUNNEL: &str = r#"
echo "dns=$(getent hosts anything.example.test | awk '{print $1}')"
echo "bytes=$(curl -sS -m 30 -o /dev/null -w '%{size_download}' http://anything.example.test/bytes/1000000)"
curl -sS -m 1 -o /dev/null http://192.168.1.1/ 2>/dev/null; echo "lan=$?"
echo "mtu=$(cat /sys/class/net/eth0/mtu)"
ping -c1 -W3 203.0.113.80 >/dev/null 2>&1; echo "ping=$?"
python3 - <<'PY'
import socket
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
s.settimeout(5)
s.sendto(b"q" * 1200, ("203.0.113.80", 7))
print("udp=%d" % len(s.recvfrom(2048)[0]))
PY
"#;

#[test]
#[ignore = "boots a VM; run with cargo xtask vm-test"]
fn a_machine_goes_out_through_wireguard() {
    use anclav_net::test_peer::TestPeer;
    let _one = one_vm();
    let peer = TestPeer::start();
    let conf = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(conf.path(), peer.conf()).unwrap();
    let arg = format!("wireguard:{}", conf.path().display());
    let e = Anclav::new("WG Test", "wg-test", &["--exit", &arg]);
    let private_key = peer
        .conf()
        .lines()
        .find_map(|l| l.strip_prefix("PrivateKey = "))
        .unwrap()
        .to_owned();
    let shown = e.ok(&["show", "wg-test"]);
    assert!(
        shown.contains("wireguard 127.0.0.1:") && !shown.contains(&private_key),
        "{shown}"
    );
    e.ok(&["start", "wg-test"]);

    let f = facts(&e.ok(&["ssh", "wg-test", THROUGH_THE_TUNNEL]));
    assert_eq!(f["dns"], "203.0.113.80", "DNS through the tunnel: {f:?}");
    assert_eq!(f["bytes"], "1000000", "{f:?}");
    assert_eq!(f["lan"], "7", "{f:?}");
    assert_eq!(f["mtu"], "1420", "{f:?}");
    assert_eq!(f["ping"], "0", "{f:?}");
    assert_eq!(f["udp"], "1200", "{f:?}");
    let seen = peer.seen();
    assert!(seen.contains(&"dns anything.example.test".to_owned()), "{seen:?}");
    assert!(seen.contains(&"http /bytes/1000000".to_owned()), "{seen:?}");
    let asked_where_the_exit_is = seen.iter().filter(|s| *s == "http /cdn-cgi/trace").count();
    assert_eq!(asked_where_the_exit_is, 1, "once, from the host's side: {seen:?}");
    assert!(e.ok(&["list"]).contains("tunnel up"));
    let log = e.net_log();
    assert!(
        log.contains(r#""proto":"udp""#) && !log.contains(&private_key),
        "{log}"
    );

    e.ok(&["stop", "wg-test"]);
    e.ok(&["rm", "wg-test"]);
}
