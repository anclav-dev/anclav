//! The browser an agent may drive, in a real machine (part of the `vm` test
//! binary, ADR 0031 § 5): it runs in a PID namespace of its own, so its `/proc`
//! lists none of the machine's other processes and no `/proc/<pid>/root` in it
//! leads into another process's view of the machine; its `/tmp` is its own; its
//! add-ons are read-only; a
//! page a program in the machine asks for still reaches it, handed over inside
//! that namespace.
//! Needs build/image with the browser layer (`run-builder.sh browser`).

use std::time::{Duration, Instant};

use super::{Anclav, one_vm};

const ID: &str = "browser-agent";
/// The newest browser process's root, as the user outside the browser sees it.
const VIEW: &str = "b=/proc/$(pgrep -n -x camoufox)/root";
const JOURNAL: &str = "sudo -n journalctl -u guest-agent -o cat --no-pager";

fn until_in_journal(e: &Anclav, words: &str) {
    let t = Instant::now();
    while !e.ok(&["ssh", ID, JOURNAL]).contains(words) {
        assert!(t.elapsed() < Duration::from_secs(90), "never said: {words}");
        std::thread::sleep(Duration::from_millis(300));
    }
}

#[test]
#[ignore = "boots a VM; run with cargo xtask vm-test"]
fn an_agents_browser_sees_only_its_own_processes() {
    let _one = one_vm();
    let e = Anclav::with_browser("Browser Agent", ID, &[]);
    e.ok(&["browser-set", ID, "--agent-control", "on"]);
    e.ok(&["start", ID]);
    // A process of the person's, outside the browser, as a harness would be.
    e.ok(&["ssh", ID, "nohup sleep 600 >/dev/null 2>&1 &"]);
    e.ok(&["browser", ID]);
    until_in_journal(&e, "takes pages");

    let names = e.ok(&[
        "ssh",
        ID,
        &format!("{VIEW}; cat $b/proc/[0-9]*/comm 2>/dev/null | sort -u"),
    ]);
    assert!(names.lines().any(|n| n == "camoufox"), "{names}");
    for outside in ["sleep", "sshd", "guest-agent", "systemd"] {
        assert!(!names.lines().any(|n| n == outside), "{outside} seen: {names}");
    }
    // The namespace's first process is the browser's own, its root the browser's.
    let first = e.ok(&[
        "ssh",
        ID,
        &format!("{VIEW}; ls $b/proc/1/root/opt/browser/camoufox"),
    ]);
    assert!(first.contains("camoufox"), "{first}");

    // Its /tmp is its own: the machine's files there are not, its display's socket is.
    e.ok(&["ssh", ID, "echo kept > /tmp/machine-marker"]);
    let tmp = e.ok(&[
        "ssh",
        ID,
        &format!("{VIEW}; ls -A $b/tmp; test -S $b/tmp/.X11-unix/X1 && echo display"),
    ]);
    assert!(!tmp.contains("machine-marker"), "{tmp}");
    assert!(tmp.contains("display"), "{tmp}");

    // Its add-ons cannot be rewritten from inside it.
    let addons = e.ok(&[
        "ssh",
        ID,
        &format!(
            "{VIEW}; for d in browser-addons tab-sleeper; do f=$b$HOME/.local/share/$d/probe; \
             if [ -d ${{f%/probe}} ]; then touch $f 2>/dev/null && echo writable || echo read-only; fi; done"
        ),
    ]);
    assert!(!addons.contains("writable"), "{addons}");

    // A page from a program in the machine is handed over inside the namespace.
    e.ok(&["ssh", ID, "xdg-open http://agent.example/"]);
    std::thread::sleep(Duration::from_secs(5));
    let journal = e.ok(&["ssh", ID, JOURNAL]);
    assert!(!journal.contains("open a page: failed"), "{journal}");

    e.ok(&["browser", ID, "--close"]);
    e.ok(&["stop", ID]);
}
