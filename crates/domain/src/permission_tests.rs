use super::*;

#[test]
fn a_cage_allows_any_grant_and_no_cage_only_asking() {
    assert_eq!(
        decide(Grant::Always, Isolation::Caged, false, false),
        Decision::Allow(AllowedBy::Always)
    );
    assert_eq!(
        decide(Grant::Always, Isolation::Uncaged, false, false),
        Decision::Ask {
            longest: Some(Grant::Session)
        },
        "outside a cage «always» works as «for this session»"
    );
    assert_eq!(
        decide(Grant::Always, Isolation::Uncaged, true, false),
        Decision::Allow(AllowedBy::Session)
    );
    assert_eq!(
        decide(Grant::Always, Isolation::NoCage, true, false),
        Decision::Ask { longest: None }
    );
    assert_eq!(
        decide(Grant::Session, Isolation::Caged, true, false),
        Decision::Allow(AllowedBy::Session)
    );
    assert_eq!(
        decide(Grant::Session, Isolation::Caged, false, false),
        Decision::Ask {
            longest: Some(Grant::Always)
        }
    );
    assert_eq!(
        decide(Grant::Ask, Isolation::Caged, true, false),
        Decision::Ask {
            longest: Some(Grant::Always)
        }
    );
}

#[test]
fn a_change_asks_again_even_under_always() {
    assert_eq!(
        decide(Grant::Always, Isolation::Caged, true, true),
        Decision::Ask {
            longest: Some(Grant::Always)
        }
    );
}

#[test]
fn an_answer_is_never_more_than_the_question_offered() {
    let always = answered(Answer::Always, Isolation::Caged);
    assert_eq!(
        always,
        Answered {
            store: Some(Grant::Always),
            session: true,
            allowed: Some(AllowedBy::Always)
        }
    );
    assert_eq!(
        answered(Answer::Always, Isolation::Uncaged).allowed,
        Some(AllowedBy::Once)
    );
    assert_eq!(answered(Answer::Session, Isolation::NoCage).store, None);
    assert_eq!(
        answered(Answer::Session, Isolation::Uncaged).store,
        Some(Grant::Session)
    );
    assert_eq!(answered(Answer::Deny, Isolation::Caged).allowed, None);
    assert_eq!(
        answered(Answer::Once, Isolation::NoCage).allowed,
        Some(AllowedBy::Once)
    );
}

#[test]
fn permissions_keep_only_what_differs_from_off() {
    let mut perms = Permissions::default();
    let me = profile_subject("work");
    let tool = tool_capability("apple/xcodebuild");
    assert_eq!(perms.get(&me, &tool), Permission::default());
    assert!(perms.is_empty());
    perms.set(
        &me,
        &tool,
        Permission {
            enabled: true,
            grant: Grant::Always,
        },
    );
    assert!(!perms.is_empty());
    assert_eq!(
        perms.enabled(&me).into_iter().collect::<Vec<_>>(),
        vec![tool.clone()]
    );
    perms.set(&me, &tool, Permission::default());
    assert!(perms.subjects.is_empty());
    perms.set(
        &me,
        &tool,
        Permission {
            enabled: false,
            grant: Grant::Session,
        },
    );
    assert!(perms.enabled(&me).is_empty());
    perms.forget(&me);
    assert!(perms.subjects.is_empty());
}

#[test]
fn plugin_subjects_share_the_same_permission_store() {
    let mut perms = Permissions::default();
    let plugin = plugin_subject("acme.formatter");
    assert_eq!(plugin, "plugin:acme.formatter");
    perms.set(
        &plugin,
        "fs:read",
        Permission {
            enabled: true,
            grant: Grant::Session,
        },
    );
    assert_eq!(
        perms.get(&plugin, "fs:read"),
        Permission {
            enabled: true,
            grant: Grant::Session,
        }
    );
    assert!(perms.enabled(&plugin).contains("fs:read"));
    perms.forget(&plugin);
    assert!(perms.is_empty());
}

#[test]
fn allowed_by_and_grant_wire_words_round_trip() {
    for by in [AllowedBy::Always, AllowedBy::Session, AllowedBy::Once] {
        assert_eq!(AllowedBy::parse(by.as_str()), Some(by));
    }
    assert_eq!(AllowedBy::parse("unknown"), None);
    assert_eq!(Grant::Ask.as_str(), "ask");
    assert_eq!(Grant::Session.as_str(), "session");
    assert_eq!(Grant::Always.as_str(), "always");
}

#[test]
fn the_shape_on_disk_is_plain_words() {
    let mut perms = Permissions::default();
    perms.set(
        "profile:a",
        "tool:rust/cargo",
        Permission {
            enabled: true,
            grant: Grant::Session,
        },
    );
    let json = serde_json::to_string(&perms).unwrap();
    assert_eq!(
        json,
        r#"{"subjects":{"profile:a":{"tool:rust/cargo":{"enabled":true,"grant":"session"}}}}"#
    );
}
