//! The host build bridge with a real machine (part of the `vm` test binary): a
//! command the machine lacks runs on the computer when it is one of the
//! computer's developer tools and Debian does not provide it, and is «not found»
//! otherwise (with Debian's install hint for Debian's own).

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use super::{Anclav, one_vm};

/// What the machine prints for a command neither it nor the computer has.
const NOT_FOUND_EXIT: &str = "code=127";

/// Runs `script` in the machine through ssh (a non-interactive bash) and returns
/// its standard output and error together.
fn in_machine(e: &Anclav, script: &str) -> String {
    let out = e.run(&["ssh", e.id, script]);
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
#[ignore = "boots a VM; run with cargo xtask vm-test"]
fn a_missing_developer_tool_runs_on_the_computer_and_nothing_else_is_reached() {
    if !Path::new("/usr/bin/xcrun").exists() {
        eprintln!("no developer tools on this computer, skipped");
        return;
    }
    let _one = one_vm();
    let e = Anclav::new("Host Build Test", "host-build-test", &[]);
    let dir = tempfile::tempdir().unwrap();
    let host = dir.path().canonicalize().unwrap().join("app");
    fs::create_dir_all(&host).unwrap();
    fs::write(host.join("README"), "a project with no build scripts\n").unwrap();
    e.ok(&["project", "add", e.id, &host.to_string_lossy(), "--as", "app"]);
    e.ok(&["host-build", "enable", e.id]);
    e.ok(&["start", e.id]);
    let t = Instant::now();
    while !e.ok(&["project", "list", e.id]).contains(" synced") {
        assert!(t.elapsed() < Duration::from_secs(120), "never synced");
        std::thread::sleep(Duration::from_millis(100));
    }

    // Linux has no xcrun: the shell's hook asks the computer, which runs it.
    let out = in_machine(&e, "cd ~/work/app && xcrun --version; echo code=$?");
    assert!(out.contains("xcrun version") && out.contains("code=0"), "{out}");
    // Confirmed once, a program that starts it itself (not a shell) finds it too.
    let out = in_machine(&e, "cd ~/work/app && env xcrun --version; echo code=$?");
    assert!(out.contains("xcrun version") && out.contains("code=0"), "{out}");

    // Not a developer tool of the computer: «not found», as without the bridge.
    for name in ["pbpaste", "no-such-tool-here"] {
        let out = in_machine(&e, &format!("cd ~/work/app && {name}; echo code=$?"));
        assert!(
            out.contains(NOT_FOUND_EXIT) && out.contains(&format!("{name}: command not found")),
            "{out}"
        );
    }
    // Outside a synced project nothing is asked.
    let out = in_machine(&e, "cd /tmp && xcodebuild -version; echo code=$?");
    assert!(out.contains(NOT_FOUND_EXIT), "{out}");
    // Linux tools always win.
    let out = in_machine(&e, "cd ~/work/app && uname -s");
    assert!(out.contains("Linux"), "{out}");
    // A tool Debian provides but the image lacks is the machine's to install:
    // never asked of the computer, no launcher, `command -v` stays empty.
    let out = in_machine(
        &e,
        "cd ~/work/app && make; echo code=$?; command -v make; echo cv=$?; \
         ls /var/lib/host-tools/bin",
    );
    assert!(
        out.contains("Command 'make' not found, but can be installed with:")
            && out.contains("sudo apt install make")
            && out.contains(NOT_FOUND_EXIT)
            && out.contains("cv=1"),
        "{out}"
    );
    // Neither a path from `command -v` nor a launcher in the listing.
    let names_make = |l: &str| l.trim() == "make" || l.trim().ends_with("/make");
    assert!(!out.lines().any(names_make), "{out}");
    // What the person installed stays out of reach even of a shell a developer
    // tool starts: refused as an argument, and denied by the sandbox when the
    // command comes from a file of the project (no approval needed for it).
    if let Ok(installed) = fs::read_dir("/opt/homebrew/bin") {
        let installed_names: Vec<String> = installed
            .flatten()
            .map(|f| f.file_name().to_string_lossy().into_owned())
            .filter(|n| n.len() > 3)
            .take(20)
            .collect();
        let out = in_machine(
            &e,
            "cd ~/work/app && host-build xcrun sh -c 'ls /opt/homebrew/bin'; echo code=$?; \
             printf 'ls /opt/homebrew/bin; echo listed=$?\\n' > probe.txt; \
             host-build xcrun sh probe.txt; echo code=$?",
        );
        assert!(out.contains("invalid build argument"), "{out}");
        assert!(
            out.contains("listed=") && !out.contains("listed=0"),
            "the shell ran, ls failed: {out}"
        );
        for name in &installed_names {
            assert!(!out.lines().any(|l| l.trim() == name), "{name} listed: {out}");
        }
    }

    // Off: the hook goes with the next start.
    e.ok(&["stop", e.id]);
    e.ok(&["host-build", "disable", e.id]);
    e.ok(&["start", e.id]);
    let out = in_machine(&e, "cd ~/work/app && xcrun --version; echo code=$?");
    assert!(out.contains(NOT_FOUND_EXIT), "{out}");
}
