use super::*;

fn name(s: &str) -> SlotName {
    SlotName::try_from(s.to_owned()).unwrap()
}

#[test]
fn a_second_account_keeps_the_first_in_the_tools_own_place() {
    let (set, added) = AccountSet::begin(name("Personal"), name("Work")).unwrap();
    assert_eq!(added.get(), 2);
    assert_eq!(set.active(), added);
    assert_eq!(set.slots()[0].id, SlotId::FIRST);
    assert_eq!(set.slots()[0].name.as_str(), "Personal");
    let settled = set.settled(Harness::Codex);
    assert_eq!(settled.slots, [SlotId::FIRST, added]);
    let wire = serde_json::to_string(&settled).unwrap();
    assert!(!wire.contains("Work") && !wire.contains("Personal"), "{wire}");
}

#[test]
fn accounts_are_few_and_their_names_differ() {
    let (mut set, _) = AccountSet::begin(name("A"), name("B")).unwrap();
    assert_eq!(set.add(name(" b ")), Err(AccountSetError::NameTaken));
    let third = set.add(name("C")).unwrap();
    assert_eq!(third.get(), 3);
    assert_eq!(set.add(name("D")), Err(AccountSetError::Full));
    assert_eq!(set.rename(third, name("a")), Err(AccountSetError::NameTaken));
    set.rename(third, name("Clients")).unwrap();
    assert_eq!(
        set.switch(SlotId::try_from(9).unwrap()),
        Err(AccountSetError::NoSuchSlot)
    );
    assert!(AccountSet::begin(name("Same"), name("same")).is_err());
}

#[test]
fn leaving_the_account_in_use_puts_the_first_left_in_use() {
    let (mut set, second) = AccountSet::begin(name("A"), name("B")).unwrap();
    set.add(name("C")).unwrap();
    set.switch(second).unwrap();
    let left = set.without_active().unwrap();
    assert_eq!(left.active(), SlotId::FIRST);
    assert_eq!(left.slots().len(), 2);
    let last = left.without_active().unwrap().without_active();
    assert!(last.is_none(), "none left");
    // A number left free is taken again by the next account.
    let (mut set, _) = AccountSet::begin(name("A"), name("B")).unwrap();
    set.switch(SlotId::FIRST).unwrap();
    let mut set = set.without_active().unwrap();
    assert_eq!(set.add(name("New")).unwrap(), SlotId::FIRST);
}

#[test]
fn only_sets_that_fit_together_are_read() {
    let ok = r#"{"slots":[{"id":1,"name":"A"},{"id":4,"name":"B"}],"active":4}"#;
    assert!(serde_json::from_str::<AccountSet>(ok).is_ok());
    for bad in [
        r#"{"slots":[],"active":1}"#,
        r#"{"slots":[{"id":1,"name":"A"}],"active":2}"#,
        r#"{"slots":[{"id":1,"name":"A"},{"id":1,"name":"B"}],"active":1}"#,
        r#"{"slots":[{"id":1,"name":"A"},{"id":2,"name":"a"}],"active":1}"#,
        r#"{"slots":[{"id":0,"name":"A"}],"active":0}"#,
        r#"{"slots":[{"id":1,"name":"A\u202e"}],"active":1}"#,
        r#"{"slots":[{"id":1,"name":"A"},{"id":2,"name":"B"},{"id":3,"name":"C"},{"id":4,"name":"D"}],"active":1}"#,
    ] {
        assert!(serde_json::from_str::<AccountSet>(bad).is_err(), "{bad}");
    }
    assert!(SlotName::try_from("x".repeat(SLOT_NAME_MAX + 1)).is_err());
    assert!(SlotName::try_from("a\nb".to_owned()).is_err());
}

#[test]
fn a_pointer_holds_one_small_number() {
    assert_eq!(SlotId::parse("2\n"), Some(SlotId::try_from(2).unwrap()));
    assert_eq!(SlotId::parse("99"), Some(SlotId::try_from(99).unwrap()));
    for bad in ["", "0", "100", "-1", "2 3", "+2", "a", "../x"] {
        assert_eq!(SlotId::parse(bad), None, "{bad}");
    }
}

#[test]
fn each_account_but_the_first_is_a_folder_of_its_own() {
    let two = SlotId::try_from(2).unwrap();
    assert_eq!(
        Harness::ClaudeCode.account_dir(two).as_deref(),
        Some(".local/state/agent-accounts/claude-code/2")
    );
    assert_eq!(
        Harness::Codex.account_dir(SlotId::FIRST),
        None,
        "the tool's own place"
    );
    assert_eq!(
        Harness::Cursor.account_dir(two).as_deref(),
        Some(".local/state/agent-accounts/cursor/2")
    );
    assert_eq!(
        Harness::Antigravity.account_dir(two).as_deref(),
        Some(".local/state/agent-accounts/antigravity/2")
    );
    assert_eq!(
        Harness::OpenCode.account_dir(two).as_deref(),
        Some(".local/state/agent-accounts/opencode/2")
    );
}

#[test]
fn accounts_are_offered_for_all_seven_harnesses() {
    let offered: Vec<Harness> = Harness::ALL.into_iter().filter(|h| h.accounts_apart()).collect();
    assert_eq!(offered, Harness::ALL);
    for h in offered {
        if let Some(home) = h.account_home() {
            let token = h.sign_in().token.unwrap();
            assert_eq!(
                h.sign_in().moved(token).map(|(var, _)| var),
                Some(home.var),
                "{h:?}"
            );
            assert!(h.account_own_vars().contains(&home.var), "{h:?}");
        } else {
            assert_eq!(h, Harness::Antigravity, "Antigravity uses --gemini-dir flag");
            assert!(h.account_own_vars().is_empty());
        }
    }
    assert_eq!(
        Harness::Cursor.account_own_vars(),
        ["XDG_CONFIG_HOME", "CURSOR_CONFIG_DIR"]
    );
    assert_eq!(
        Harness::OpenCode.account_own_vars(),
        ["XDG_DATA_HOME", "OPENCODE_DB"]
    );
}

#[test]
fn the_launcher_reads_the_pointer_and_leaves_a_variable_the_person_set() {
    let lines = Harness::Codex.account_launch().unwrap();
    assert!(
        lines.contains("read -r _account < \"$HOME/.local/state/agent-accounts/codex/active\""),
        "{lines}"
    );
    assert!(lines.contains("[ -n \"${CODEX_HOME+x}\" ] || export CODEX_HOME=\"$HOME/.local/state/agent-accounts/codex/$_account\""));
    assert!(
        lines.contains("[2-9]|[1-9][0-9])"),
        "the first is the tool's own place"
    );
    let cursor = Harness::Cursor.account_launch().unwrap();
    assert!(cursor.contains("[ -z \"${XDG_CONFIG_HOME+x}\" ] && [ -z \"${CURSOR_CONFIG_DIR+x}\" ]"));
    assert!(cursor.contains("export XDG_CONFIG_HOME=\"$HOME/.local/state/agent-accounts/cursor/$_account\""));
    assert!(
        cursor.contains(
            "export CURSOR_CONFIG_DIR=\"$HOME/.local/state/agent-accounts/cursor/$_account/cursor\""
        )
    );
    let opencode = Harness::OpenCode.account_launch().unwrap();
    assert!(
        opencode.contains("export XDG_DATA_HOME=\"$HOME/.local/state/agent-accounts/opencode/$_account\"")
    );
    assert!(opencode.contains("unset OPENCODE_AUTH_CONTENT"));
    let agy = Harness::Antigravity.account_launch().unwrap();
    assert!(agy.contains("_agy_dir=\"$HOME/.local/state/agent-accounts/antigravity/$_account\""));
    assert!(agy.contains("--gemini-dir|--gemini-dir=*|-gemini-dir|-gemini-dir=*"));
    for h in Harness::ALL {
        let text = h.account_launch().unwrap();
        assert!(
            !text.contains("anclav"),
            "nothing named after the project: {text}"
        );
    }
}

#[test]
fn a_stored_profile_keeps_only_the_sets_it_can_read() {
    #[derive(serde::Deserialize)]
    struct Kept {
        #[serde(deserialize_with = "crate::harness::known_account_sets")]
        accounts: std::collections::BTreeMap<Harness, AccountSet>,
    }
    let good = r#"{"slots":[{"id":1,"name":"A"},{"id":2,"name":"B"}],"active":2}"#;
    let kept: Kept = serde_json::from_str(&format!(
        r#"{{"accounts":{{"codex":{good},"cursor":{good},"antigravity":{good},"opencode":{good},"gemini":{good},"kimi":{{"slots":[],"active":1}}}}}}"#
    ))
    .unwrap();
    assert_eq!(
        kept.accounts.keys().copied().collect::<Vec<_>>(),
        [
            Harness::Codex,
            Harness::Antigravity,
            Harness::Cursor,
            Harness::OpenCode,
        ]
    );
}

#[test]
fn a_set_names_the_folder_it_removes_and_never_the_first() {
    let two = SlotId::try_from(2).unwrap();
    let set = SettledSet::none(Harness::Codex)
        .removing(two)
        .removing(SlotId::FIRST);
    assert_eq!(
        set.remove,
        [two],
        "the tool's own place is never a folder to remove"
    );
    let wire = serde_json::to_string(&SettledSet::none(Harness::Codex)).unwrap();
    assert!(!wire.contains("remove"), "{wire}");
}
