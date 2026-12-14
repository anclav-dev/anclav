//! Who is signed in, in a real machine (part of the `vm` test binary, ADR
//! 0010): Claude Code's account files written with made-up values, then read
//! back by the agent as the machine's user: the email and the plan come out,
//! the token never does; a sign-out forgets the token's file there.

use super::{Anclav, one_vm};

const ID: &str = "accounts-test";
const TOKEN: &str = "sk-ant-oat01-NEVER-LEAVES-THE-MACHINE";

#[test]
#[ignore = "boots a VM; run with cargo xtask vm-test"]
fn only_the_email_and_plan_leave_the_machine_and_a_sign_out_forgets_the_token() {
    let _one = one_vm();
    let e = Anclav::new("Accounts Test", ID, &[]);
    e.ok(&["start", ID]);
    assert_eq!(e.ok(&["harness", "accounts", ID]).trim(), "", "nothing signed in");
    let write = format!(
        "mkdir -p ~/.claude && umask 077 && \
         printf '%s' '{{\"oauthAccount\":{{\"emailAddress\":\"chris@example.com\",\"displayName\":\"Chris\"}}}}' > ~/.claude.json && \
         printf '%s' '{{\"claudeAiOauth\":{{\"accessToken\":\"{TOKEN}\",\"refreshToken\":\"{TOKEN}\",\"subscriptionType\":\"max\"}}}}' > ~/.claude/.credentials.json"
    );
    e.ok(&["ssh", ID, &write]);

    let told = e.ok(&["harness", "accounts", ID]);
    assert_eq!(told.trim(), "claude-code  chris@example.com · Max");
    assert!(!told.contains("NEVER"), "{told}");

    e.ok(&["harness", "sign-out", ID, "claude-code"]);
    let left = e.ok(&[
        "ssh",
        ID,
        "ls -a ~/.claude; test -e ~/.claude.json && echo config",
    ]);
    assert!(
        !left.contains(".credentials.json") && left.contains("config"),
        "{left}"
    );
    assert_eq!(e.ok(&["harness", "accounts", ID]).trim(), "", "signed out");
    e.ok(&["stop", ID]);
}
