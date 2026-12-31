//! No-telemetry presets in a real machine (part of the `vm` test binary): the
//! variables in ssh sessions and login shells, telemetry hosts refused at the exit,
//! the tools' API hosts reachable, and apt's mirrors.

use std::time::{Duration, Instant};

use super::{Anclav, facts, one_vm};

/// Prints `name=value` lines: variables of a plain ssh command, a login shell and
/// sudo, and what curl makes of a telemetry host and an API host (its exit code: 6
/// is "could not resolve", 0 any HTTP answer). `sni` and `host` reach a telemetry
/// service by address with its name only in the TLS hello or the HTTP request.
const INSIDE: &str = r#"
echo "ssh_claude=${CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC:-unset}"
echo "ssh_dnt=${DO_NOT_TRACK:-unset}"
echo "login_kimi=$(bash -lc 'echo ${KIMI_DISABLE_TELEMETRY:-unset}')"
echo "sudo_dnt=$(sudo -n sh -c 'echo ${DO_NOT_TRACK:-unset}')"
curl -sS -m 20 -o /dev/null --resolve statsig.anthropic.com:443:1.1.1.1 https://statsig.anthropic.com 2>/dev/null; echo "sni=$?"
curl -sS -m 20 -o /dev/null -H 'Host: statsig.anthropic.com' http://1.1.1.1/ 2>/dev/null; echo "host=$?"
curl -sS -m 20 -o /dev/null https://statsig.anthropic.com 2>/dev/null; echo "statsig=$?"
curl -sS -m 20 -o /dev/null https://metrics.example.com 2>/dev/null; echo "custom=$?"
curl -sS -m 30 -o /dev/null https://api.anthropic.com 2>/dev/null; echo "api=$?"
"#;

const COULD_NOT_RESOLVE: &str = "6";

/// apt through the exit: the image comes without package lists (they would be
/// old), so `apt-get update` comes first, and then a package is found. Prints
/// its exit code, how many warnings it gave, and whether `sqlite3` is found.
const APT: &str = r#"
out=$(sudo -n apt-get -q update 2>&1); echo "update=$?"
echo "warnings=$(printf '%s\n' "$out" | grep -c '^W:')"
sudo -n apt-get -q -s install sqlite3 >/dev/null 2>&1; echo "found=$?"
"#;

impl Anclav {
    /// Stops the machine and starts it again; returns how long the start took.
    fn timed_restart(&self) -> Duration {
        self.ok(&["stop", self.id]);
        let t = Instant::now();
        self.ok(&["start", self.id]);
        t.elapsed()
    }

    fn refusals(&self) -> String {
        let runs = std::fs::read_dir(self.data().join("run")).unwrap();
        runs.flatten()
            .map(|d| std::fs::read_to_string(d.path().join("net-refused.log")).unwrap_or_default())
            .collect()
    }
}

#[test]
#[ignore = "boots a VM; run with cargo xtask vm-test"]
fn presets_turn_telemetry_off_in_the_guest_and_at_the_exit() {
    let _one = one_vm();
    let e = Anclav::with_browser("Preset Test", "preset-test", &["--exit", "system"]);
    let shown = e.ok(&["show", "preset-test"]);
    assert!(shown.contains("presets     on: claude-code"), "{shown}");
    e.ok(&["set", "preset-test", "--block", "metrics.example.com"]);
    e.ok(&["start", "preset-test"]);

    let on = facts(&e.ok(&["ssh", "preset-test", INSIDE]));
    // Harness-specific opt-out variables are scoped to installed harnesses;
    // DO_NOT_TRACK stays active in ssh, login shells, and sudo.
    assert_eq!(on["ssh_claude"], "unset", "{on:?}");
    assert_eq!(on["ssh_dnt"], "1", "{on:?}");
    assert_eq!(on["login_kimi"], "unset", "{on:?}");
    assert_eq!(on["sudo_dnt"], "1", "{on:?}");
    // Reset before the TLS handshake or the request went anywhere.
    assert!(!["0", "60"].contains(&on["sni"].as_str()), "{on:?}");
    assert_ne!(on["host"], "0", "{on:?}");
    assert_eq!(on["statsig"], COULD_NOT_RESOLVE, "{on:?}");
    assert_eq!(on["custom"], COULD_NOT_RESOLVE, "{on:?}");
    assert_eq!(on["api"], "0", "the API host answers: {on:?}");
    let apt = facts(&e.ok(&["ssh", "preset-test", APT]));
    assert_eq!(apt["update"], "0", "{apt:?}");
    assert_eq!(apt["warnings"], "0", "no source named twice: {apt:?}");
    assert_eq!(apt["found"], "0", "{apt:?}");
    let refused = e.refusals();
    assert!(
        refused
            .lines()
            .any(|l| l.contains("statsig.anthropic.com") && l.contains("blocked by preset claude-code")),
        "{refused}"
    );
    assert!(refused.contains("blocked by the profile's list"), "{refused}");
    assert!(!refused.contains("api.anthropic.com"), "{refused}");
    assert!(
        refused.contains(r#""dest":"statsig.anthropic.com:443""#)
            && refused.contains(r#""dest":"statsig.anthropic.com:80""#),
        "the names in the hello and the request: {refused}"
    );

    // Turned off: the variables and the refusal go at the next start, shared ones stay.
    e.ok(&[
        "set",
        "preset-test",
        "--preset",
        "claude-code=off",
        "--preset",
        "kimi=off",
        "--unblock",
        "metrics.example.com",
    ]);
    let with_presets = e.timed_restart();
    let off = facts(&e.ok(&["ssh", "preset-test", INSIDE]));
    assert_eq!(off["ssh_claude"], "unset", "{off:?}");
    assert_eq!(off["login_kimi"], "unset", "{off:?}");
    // The agent tools' own opt-out stays whatever the presets (`FRONTEND_ENV`).
    assert_eq!(off["ssh_dnt"], "1", "{off:?}");
    assert_ne!(off["custom"], COULD_NOT_RESOLVE, "{off:?}");

    // All off: the files hold nothing of the presets, only the browser's opener,
    // the agent tools' own opt-outs (always on) and the roots the request
    // journal's authority is read from (ADR 0025).
    let all_off: Vec<String> = ["claude-code", "codex", "copilot", "cursor", "kimi", "opencode"]
        .iter()
        .flat_map(|p| ["--preset".to_owned(), format!("{p}=off")])
        .collect();
    let mut args = vec!["set", "preset-test"];
    args.extend(all_off.iter().map(String::as_str));
    e.ok(&args);
    let without = e.timed_restart();
    let files = e.ok(&["ssh", "preset-test", "cat /etc/profile.d/environment.sh"]);
    let roots = [
        "NODE_EXTRA_CA_CERTS",
        "SSL_CERT_FILE",
        "REQUESTS_CA_BUNDLE",
        "CODEX_CA_CERTIFICATE",
    ];
    let mut rest: Vec<&str> = files
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !roots.iter().any(|r| l.starts_with(&format!("export {r}="))))
        .collect();
    rest.sort_unstable();
    assert_eq!(
        rest,
        [
            "export BROWSER=/usr/local/bin/x-www-browser",
            "export DO_NOT_TRACK=1",
        ],
        "{files}"
    );
    eprintln!("start with presets {with_presets:?}, without {without:?}");
    e.ok(&["stop", "preset-test"]);
}
