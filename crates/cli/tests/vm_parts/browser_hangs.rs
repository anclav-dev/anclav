//! A browser job that hangs in a real machine (part of the `vm` test binary)
//! holds up nothing else and ends at its limit: a start whose browser is
//! stopped before it takes pages is ended and said so; a cookie import
//! whose `sqlite3` is stopped leaves the agent reading every other ask (a
//! provider's key reaches new sessions meanwhile), ends at its limit, and the
//! browser opens after it. The agent's journal tells each step. Needs build/image
//! with the browser layer.

use std::time::{Duration, Instant};

use crate::{Anclav, one_vm};

const ID: &str = "hang-test";
const KEY: &str = "sk-anclav-test-moonshot-hang-1";
/// Stops every process named `$1` as soon as one is there, in the background.
const STOP_WHEN_THERE: &str =
    "sudo -n sh -c 'until pkill -STOP -x \"$0\"; do :; done' {} >/dev/null 2>&1 </dev/null &";

fn stop_when_there(e: &Anclav, name: &str) {
    e.ok(&["ssh", ID, &STOP_WHEN_THERE.replace("{}", name)]);
}

fn journal(e: &Anclav) -> String {
    e.ok(&["ssh", ID, "sudo -n journalctl -u guest-agent -o cat --no-pager"])
}

#[test]
#[ignore = "boots a VM; run with cargo xtask vm-test"]
fn a_hung_browser_job_holds_up_nothing_else_and_ends_at_its_limit() {
    let _one = one_vm();
    let e = Anclav::with_browser("Hang Test", ID, &[]);
    e.ok(&["start", ID]);

    // A start that hangs is ended at its limit and said to have timed out.
    stop_when_there(&e, "camoufox");
    let t = Instant::now();
    let out = e.run(&["browser", ID, "--check"]);
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success() && said.contains("timed out after 40 s"),
        "{said}"
    );
    assert!(t.elapsed() < Duration::from_secs(55), "{:?}", t.elapsed());
    let left = e.ok(&["ssh", ID, "pgrep -c -x camoufox || true"]);
    assert_eq!(left.trim(), "0", "nothing of it stays");

    // Work on the data hangs (an import always runs `sqlite3`); the agent
    // still reads every ask meanwhile.
    let file = e.home.path().join("cookies.txt");
    std::fs::write(
        &file,
        "hang.example\tFALSE\t/\tFALSE\t4102444800\tsession\tsecret-cookie\n",
    )
    .unwrap();
    stop_when_there(&e, "sqlite3");
    std::thread::scope(|s| {
        let import = s.spawn(|| e.run(&["browser", "cookies", "import", ID, file.to_str().unwrap()]));
        e.ok(&[
            "ssh",
            ID,
            "timeout 30 sh -c 'until ps -o stat= -C sqlite3 | grep -q T; do sleep 0.1; done'",
        ]);
        e.ok_with_input(&["provider", "set", ID, "moonshot"], &format!("{KEY}\n"));
        let key = e.ok(&["ssh", ID, "echo ${MOONSHOT_API_KEY:-unset}"]);
        assert_eq!(key.trim(), KEY, "a new session has the key at once");
        let t = Instant::now();
        let out = import.join().unwrap();
        assert!(!out.status.success(), "the hung import fails");
        assert!(t.elapsed() < Duration::from_secs(70), "{:?}", t.elapsed());
    });
    let left = e.ok(&["ssh", ID, "pgrep -c -x sqlite3 || true"]);
    assert_eq!(left.trim(), "0", "the stopped sqlite3 is ended");

    // The browser opens after it.
    assert!(e.ok(&["browser", ID, "--check"]).contains("browser running"));
    let journal = journal(&e);
    for line in [
        "browser open check page: started",
        "took no pages within 40 s, ended",
        "browser cookies import: failed after",
        "timed out after 60 s",
        "the sessions' keys replaced",
        "takes pages",
    ] {
        assert!(journal.contains(line), "{line:?} not in:\n{journal}");
    }
    assert!(
        !journal.contains(KEY) && !journal.contains("secret-cookie"),
        "no key or cookie in the journal"
    );
    e.ok(&["stop", ID]);
}
