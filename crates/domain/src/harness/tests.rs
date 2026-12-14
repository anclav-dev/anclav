use super::*;

#[test]
fn every_catalog_entry_makes_a_valid_plan() {
    for h in Harness::ALL {
        let plan = install_plan(h, Credential::Key, None).unwrap();
        let own = plan.last().unwrap();
        assert_eq!(own.id.as_str(), h.id());
        assert!(!own.commands.is_empty(), "{h:?}");
        // Nothing unchecked: every artifact has its vendor's digest.
        assert!(
            matches!(&own.digest, Digest::Sha256(d) if d.len() == 64)
                || matches!(&own.digest, Digest::Sha512(_))
        );
        // Round trip through the wire format the agent decodes.
        let json = serde_json::to_string(&plan).unwrap();
        assert_eq!(serde_json::from_str::<Vec<Install>>(&json).unwrap(), plan);
    }
    let ids: Vec<&str> = Harness::ALL.into_iter().map(Harness::id).collect();
    assert_eq!(
        ids,
        [
            "claude-code",
            "codex",
            "antigravity",
            "copilot",
            "cursor",
            "kimi",
            "opencode"
        ]
    );
}

#[test]
fn a_harness_installs_and_goes_as_its_own_folder() {
    assert_eq!(
        install_plan(Harness::Codex, Credential::Key, None).unwrap().len(),
        1
    );
    let ids = |v: Vec<PlainName>| v.iter().map(|n| n.as_str().to_owned()).collect::<Vec<_>>();
    assert_eq!(ids(removal(Harness::Codex).unwrap()), ["codex"]);
}

#[test]
fn installed_harnesses_turn_their_updaters_off() {
    let vars = environment([Harness::ClaudeCode, Harness::Copilot, Harness::Codex]);
    let names: Vec<&str> = vars.iter().map(EnvVar::name).collect();
    assert_eq!(names, ["COPILOT_AUTO_UPDATE", "DISABLE_AUTOUPDATER"]);
    assert!(environment([]).is_empty());
}

#[test]
fn a_harness_signed_in_to_runs_without_the_keys() {
    let none = BTreeSet::new();
    assert_eq!(Harness::ClaudeCode.credential(&none), Credential::Key);
    assert_eq!(
        Harness::Antigravity.credential(&none),
        Credential::SignIn,
        "reads no key"
    );
    let signed: BTreeSet<Harness> = [Harness::ClaudeCode].into();
    assert_eq!(Harness::ClaudeCode.credential(&signed), Credential::SignIn);
    let plan = install_plan(Harness::ClaudeCode, Credential::SignIn, None).unwrap();
    let without: Vec<&str> = plan[0].without.iter().map(VarName::as_str).collect();
    assert_eq!(without, ["ANTHROPIC_API_KEY"]);
    assert!(
        install_plan(Harness::ClaudeCode, Credential::Key, None).unwrap()[0]
            .without
            .is_empty()
    );
}

#[test]
fn every_sign_in_reaches_the_machines_page_opener() {
    let own = |h| install_plan(h, Credential::Key, None).unwrap().pop().unwrap();
    let cursor = own(Harness::Cursor);
    let without: Vec<&str> = cursor.without.iter().map(VarName::as_str).collect();
    assert_eq!(without, ["SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY"]);
    let codex = own(Harness::Codex);
    assert!(codex.without.is_empty(), "calls it anyway");
    assert_eq!(
        cursor.launcher("/opt/harness/cursor/1/cursor-agent").unwrap(),
        "#!/bin/sh\nunset SSH_CONNECTION SSH_CLIENT SSH_TTY\nexec /opt/harness/cursor/1/cursor-agent \"$@\"\n"
    );
    assert_eq!(codex.launcher("/x"), None, "a plain link");
}

#[test]
fn a_profile_that_installed_a_removed_tool_still_loads() {
    // Gemini CLI (replaced by Antigravity CLI) and Grok CLI left the catalog.
    #[derive(serde::Deserialize)]
    struct Kept {
        #[serde(deserialize_with = "known_installs")]
        harnesses: BTreeMap<Harness, String>,
        #[serde(deserialize_with = "known_ids")]
        signs_in: BTreeSet<Harness>,
    }
    let kept: Kept = serde_json::from_str(
        r#"{"harnesses":{"gemini":"0.72.1","grok":"2.0.15","codex":"0.174.0"},"signs_in":["gemini","grok","codex"]}"#,
    )
    .unwrap();
    assert_eq!(
        kept.harnesses.keys().copied().collect::<Vec<_>>(),
        [Harness::Codex]
    );
    assert_eq!(kept.signs_in.into_iter().collect::<Vec<_>>(), [Harness::Codex]);
}
