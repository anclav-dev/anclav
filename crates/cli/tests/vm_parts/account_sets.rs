//! Several accounts of a harness in a real machine (part of the `vm` test
//! binary, ADR 0037): Kimi Code installed and signed in to with made-up token
//! files; a second account is its own folder the launcher points the tool at
//! (`KIMI_CODE_HOME`), a switch moves no file, a folder or sign-in is not
//! forgotten while the tool runs; a boot of a profile without the accounts
//! keeps their folders, and a copy that took none removes them.

use super::{Anclav, one_vm};

const ID: &str = "accounts-apart-test";
const ROOT: &str = "~/.local/state/agent-accounts/kimi";
const FIRST: &str = "~/.kimi-code/credentials/kimi-code.json";

fn signed_in(e: &Anclav) -> bool {
    e.ok(&["harness", "accounts", ID]).contains("kimi")
}

#[test]
#[ignore = "boots a VM; run with cargo xtask vm-test"]
fn accounts_live_in_folders_of_their_own_and_a_switch_moves_no_file() {
    let _one = one_vm();
    let e = Anclav::new("Accounts Apart Test", ID, &["--exit", "system"]);
    e.ok(&["start", ID]);
    e.ok(&["harness", "install", ID, "kimi"]);
    e.ok(&["harness", "use", ID, "kimi", "sign-in"]);
    let first = format!("mkdir -p ~/.kimi-code/credentials && umask 077 && printf T1 > {FIRST}");
    e.ok(&["ssh", ID, &first]);
    assert!(signed_in(&e), "the first account");

    let added = e.ok(&[
        "harness", "account", "add", ID, "kimi", "Work", "--first", "Personal",
    ]);
    assert!(
        added.contains("* 2   Work") && added.contains("  1   Personal"),
        "{added}"
    );
    let inside = e.ok(&[
        "ssh",
        ID,
        &format!("cat {ROOT}/active; stat -c %a {ROOT}/2; grep -c KIMI_CODE_HOME /usr/local/bin/kimi"),
    ]);
    assert_eq!(
        inside.split_whitespace().collect::<Vec<_>>(),
        ["2", "700", "1"],
        "{inside}"
    );
    assert!(!signed_in(&e), "the new account is not signed in yet");
    // The launcher points a new session at the folder; the tool signs in there.
    let lines = "sed -n '/read -r _account/,/unset _account/p' /usr/local/bin/kimi";
    let env = e.ok(&[
        "ssh",
        ID,
        &format!("{lines} | sh -c '. /dev/stdin; echo $KIMI_CODE_HOME'"),
    ]);
    assert!(
        env.trim().ends_with("/.local/state/agent-accounts/kimi/2"),
        "{env}"
    );
    e.ok(&[
        "ssh",
        ID,
        &format!("mkdir -p {ROOT}/2/credentials && printf T2 > {ROOT}/2/credentials/kimi-code.json"),
    ]);
    assert!(signed_in(&e), "the second account, in its folder");

    let switched = e.ok(&["harness", "account", "switch", ID, "kimi", "Personal"]);
    assert!(switched.contains("* 1   Personal"), "{switched}");
    let kept = e.ok(&[
        "ssh",
        ID,
        &format!("test -e {ROOT}/active || echo none; cat {FIRST} {ROOT}/2/credentials/kimi-code.json"),
    ]);
    assert_eq!(kept.trim(), "none\nT1T2", "both sign-ins stay where they are");

    // A session runs the tool: its sign-in is not forgotten under it.
    let busy = "sudo -n cp /bin/sleep /opt/harness/kimi/2.9.1/held && (nohup /opt/harness/kimi/2.9.1/held 120 >/dev/null 2>&1 &)";
    e.ok(&["ssh", ID, busy]);
    let refused = e.run(&["harness", "account", "sign-out", ID, "kimi"]);
    assert!(!refused.status.success());
    let said = String::from_utf8_lossy(&refused.stderr);
    assert!(said.contains("running in the machine"), "{said}");
    // By its name: a pattern would match this command's own shell too.
    e.ok(&[
        "ssh",
        ID,
        "pkill -x held; sudo -n rm -f /opt/harness/kimi/2.9.1/held",
    ]);
    let left = e.ok(&["harness", "account", "sign-out", ID, "kimi"]);
    assert!(
        left.contains("* 2   Work") && !left.contains("Personal"),
        "{left}"
    );
    let gone = e.ok(&[
        "ssh",
        ID,
        &format!("test -e {FIRST} || echo gone; cat {ROOT}/active"),
    ]);
    assert_eq!(
        gone.split_whitespace().collect::<Vec<_>>(),
        ["gone", "2"],
        "{gone}"
    );

    boots_remove_only_on_a_copy(&e);
}

/// A boot of a profile without the accounts keeps their folders; a copy's
/// start removes them.
fn boots_remove_only_on_a_copy(e: &Anclav) {
    // A profile saved without the accounts (an older app, a set this version
    // cannot read): a boot removes nothing.
    let path = e.data().join(format!("profiles/{ID}/profile.json"));
    let edit = |change: &dyn Fn(&mut serde_json::Map<String, serde_json::Value>)| {
        e.ok(&["stop", ID]);
        let mut profile: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        change(profile.as_object_mut().unwrap());
        std::fs::write(&path, serde_json::to_vec_pretty(&profile).unwrap()).unwrap();
        e.ok(&["start", ID]);
    };
    edit(&|p| {
        p.remove("accounts");
    });
    let token2 = format!("{ROOT}/2/credentials/kimi-code.json");
    let kept = e.ok(&["ssh", ID, &format!("test -e {token2} && echo kept")]);
    assert_eq!(kept.trim(), "kept");

    // A copy that took none of the accounts: its start removes them, and the
    // app forgets the flag once the machine says it is done.
    edit(&|p| {
        p.insert("forget_other_accounts".into(), true.into());
    });
    let after = e.ok(&[
        "ssh",
        ID,
        &format!("test -e {ROOT}/2 && echo kept || echo removed"),
    ]);
    assert_eq!(after.trim(), "removed");
    e.ok(&["harness", "accounts", ID]);
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(!saved.contains("forget_other_accounts"), "{saved}");
    e.ok(&["stop", ID]);
}
