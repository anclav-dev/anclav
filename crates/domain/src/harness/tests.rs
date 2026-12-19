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

#[test]
fn a_harness_signed_in_to_launches_the_account_in_use() {
    let signed = install_plan(Harness::Codex, Credential::SignIn, None)
        .unwrap()
        .pop()
        .unwrap();
    assert!(signed.accounts);
    let launcher = signed.launcher("/opt/harness/codex/1/bin/codex").unwrap();
    assert!(launcher.contains("export CODEX_HOME=\"$HOME/.local/state/agent-accounts/codex/$_account\""));
    assert!(
        launcher.ends_with("exec /opt/harness/codex/1/bin/codex \"$@\"\n"),
        "{launcher}"
    );
    let keyed = install_plan(Harness::Codex, Credential::Key, None)
        .unwrap()
        .pop()
        .unwrap();
    assert!(
        !keyed.accounts && keyed.launcher("/x").is_none(),
        "a key needs no accounts"
    );
    let cursor = install_plan(Harness::Cursor, Credential::SignIn, None)
        .unwrap()
        .pop()
        .unwrap();
    assert!(cursor.accounts, "Cursor supports accounts apart");
    let cursor_launcher = cursor.launcher("/opt/harness/cursor/1/cursor-agent").unwrap();
    assert!(cursor_launcher.contains("XDG_CONFIG_HOME"));
    assert!(cursor_launcher.contains("CURSOR_CONFIG_DIR"));

    let agy = install_plan_with_permission(
        Harness::Antigravity,
        Credential::SignIn,
        None,
        PermissionMode::Auto,
    )
    .unwrap()
    .pop()
    .unwrap();
    assert!(agy.accounts, "Antigravity supports accounts apart");
    let agy_launcher = agy.launcher("/opt/harness/antigravity/1/antigravity").unwrap();
    assert!(
        agy_launcher.contains(
            "exec /opt/harness/antigravity/1/antigravity --gemini-dir \"$_agy_dir\" --mode auto \"$@\""
        ),
        "{agy_launcher}"
    );
    assert!(
        agy_launcher
            .contains("exec /opt/harness/antigravity/1/antigravity --gemini-dir \"$_agy_dir\" \"$@\""),
        "{agy_launcher}"
    );

    let opencode = install_plan(Harness::OpenCode, Credential::SignIn, None)
        .unwrap()
        .pop()
        .unwrap();
    assert!(opencode.accounts, "OpenCode supports accounts apart");
    let oc_launcher = opencode.launcher("/opt/harness/opencode/1/opencode").unwrap();
    assert!(oc_launcher.contains("XDG_DATA_HOME"));
    assert!(oc_launcher.contains("unset OPENCODE_AUTH_CONTENT"));

    // Decoded by an agent that knows no accounts, it is a launcher as before.
    let wire = serde_json::to_string(&keyed).unwrap();
    assert!(!wire.contains("accounts"), "{wire}");
}

#[test]
fn every_catalog_harness_has_distinct_verified_x86_64_and_arm64_artifacts() {
    for h in Harness::ALL {
        let pkg = h.package();
        let arm = pkg.artifact_for("aarch64");
        let x86 = pkg.artifact_for("x86_64");
        assert_eq!(arm.url, pkg.artifact.url);
        assert_eq!(x86.url, pkg.artifact_x86_64.url);
        assert_ne!(arm.url, x86.url, "{h:?} must have distinct arm64 and x86_64 URLs");
        assert_ne!(
            h.catalog_digest_for("aarch64"),
            h.catalog_digest_for("x86_64"),
            "{h:?} must have distinct arm64 and x86_64 digests"
        );
        for alias in ["x86_64", "amd64", "linux-x86_64", "linux-x64"] {
            assert_eq!(pkg.artifact_for(alias).url, x86.url, "{h:?} {alias}");
            assert_eq!(
                HarnessCacheKey::for_catalog_arch(h, alias).unwrap().arch.as_str(),
                "linux-x86_64"
            );
        }
        for alias in ["aarch64", "arm64", "linux-arm64"] {
            assert_eq!(pkg.artifact_for(alias).url, arm.url, "{h:?} {alias}");
            assert_eq!(
                HarnessCacheKey::for_catalog_arch(h, alias).unwrap().arch.as_str(),
                "linux-arm64"
            );
        }
        let plan_x86 = h
            .install_plan_for_version_and_arch(None, Credential::Key, None, PermissionMode::Ask, "x86_64")
            .unwrap();
        let own = plan_x86.last().unwrap();
        assert_eq!(own.url.as_str(), x86.url);
        assert_eq!(own.digest, h.catalog_digest_for("x86_64"));
        let json = serde_json::to_string(&plan_x86).unwrap();
        assert_eq!(serde_json::from_str::<Vec<Install>>(&json).unwrap(), plan_x86);
    }
}
