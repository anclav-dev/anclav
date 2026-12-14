//! Harnesses and keys in a real machine (part of the `vm` test binary): Kimi Code
//! installed through the system exit from its pinned download, checked against
//! its vendor's digest; a provider's key in ssh sessions and login shells but on
//! no disk, given to a running machine at once, and not to a harness signed in to.

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Instant;

use super::{Anclav, one_vm};

const KEY: &str = "sk-anclav-test-moonshot-1234";
const LIVE_KEY: &str = "sk-anclav-test-openai-5678";

impl Anclav {
    /// `anclav <args>` with `input` on stdin, as a key is given.
    pub(crate) fn ok_with_input(&self, args: &[&str], input: &str) -> String {
        let mut child = Command::new(&self.bin)
            .args(args)
            .env("ANCLAV_HOME", self.data())
            .env("ANCLAV_VAULT", "file")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        let out = child.wait_with_output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(
            out.status.success(),
            "anclav {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        text
    }
}

/// `name=value` lines from the machine.
const INSIDE: &str = r#"
echo "ssh_key=${MOONSHOT_API_KEY:-unset}"
echo "login_key=$(bash -lc 'echo ${MOONSHOT_API_KEY:-unset}')"
echo "live_key=${OPENAI_API_KEY:-unset}"
echo "version=$(kimi --version 2>&1 | tr -d '\n' | cut -c1-60)"
echo "owner=$(stat -c %U /opt/harness/kimi/2.9.1/kimi)"
echo "updater=${KIMI_CODE_NO_AUTO_UPDATE:-unset}"
echo "on_disk=$(sudo -n grep -rIl sk-anclav-test /etc /home /opt /root /var/log /tmp 2>/dev/null | head -1)"
echo "mb=$(du -sm /opt/harness | cut -f1)"
"#;

fn facts(text: &str) -> std::collections::BTreeMap<String, String> {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.to_owned(), v.trim().to_owned()))
        .collect()
}

#[test]
#[ignore = "boots a VM; run with cargo xtask vm-test"]
fn a_harness_installs_checked_and_keys_reach_only_the_sessions() {
    let _one = one_vm();
    let e = Anclav::new("Harness Test", "harness-test", &["--exit", "system"]);
    e.ok_with_input(
        &["provider", "set", "harness-test", "moonshot"],
        &format!("{KEY}\n"),
    );
    assert!(
        e.ok(&["provider", "list", "harness-test"])
            .contains("moonshot     Moonshot (Kimi)    key kept")
    );
    // The key is in the vault, not in the profile.
    let profile = std::fs::read_to_string(e.data().join("profiles/harness-test/profile.json")).unwrap();
    assert!(
        !profile.contains(KEY) && profile.contains("moonshot"),
        "{profile}"
    );
    e.ok(&["start", "harness-test"]);

    let t = Instant::now();
    let done = e.ok(&["harness", "install", "harness-test", "kimi"]);
    eprintln!(
        "harness install: {} in {:.1} s",
        done.trim(),
        t.elapsed().as_secs_f64()
    );
    // A key given while it runs reaches the next session.
    e.ok_with_input(
        &["provider", "set", "harness-test", "openai"],
        &format!("{LIVE_KEY}\n"),
    );

    let got = facts(&e.ok(&["ssh", "harness-test", INSIDE]));
    eprintln!("inside: version {}, {} MB", got["version"], got["mb"]);
    assert_eq!(got["ssh_key"], KEY, "{got:?}");
    assert_eq!(got["login_key"], KEY, "{got:?}");
    assert_eq!(got["live_key"], LIVE_KEY, "{got:?}");
    assert!(got["version"].contains("2.9.1"), "{got:?}");
    assert_eq!(got["owner"], "root", "{got:?}");
    assert_eq!(got["updater"], "1", "{got:?}");
    assert_eq!(got["on_disk"], "", "no file holds a key: {got:?}");

    // Signed in to: its command runs without the key, the others keep it.
    e.ok(&["harness", "use", "harness-test", "kimi", "sign-in"]);
    let launcher = e.ok(&[
        "ssh",
        "harness-test",
        "cat /usr/local/bin/kimi; echo key=${MOONSHOT_API_KEY:-unset}",
    ]);
    assert!(launcher.contains("unset MOONSHOT_API_KEY"), "{launcher}");
    assert!(launcher.contains(&format!("key={KEY}")), "{launcher}");

    e.ok(&["harness", "remove", "harness-test", "kimi"]);
    let gone = e.ok(&["ssh", "harness-test", "ls /opt/harness /usr/local/bin; echo end"]);
    assert!(!gone.contains("kimi"), "{gone}");
    e.ok(&["stop", "harness-test"]);
}
