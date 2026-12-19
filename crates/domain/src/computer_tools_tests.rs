use super::*;
use crate::permission::profile_subject;

#[test]
fn tool_ask_serializes_in_camel_case_with_explicit_null_longest() {
    let run_ask = ToolAsk {
        id: "ask-1".into(),
        profile_id: "client-a".into(),
        kind: ToolAskKind::Run,
        tool_id: "apple/xcodebuild".into(),
        tool_name: "xcodebuild".into(),
        version: Some("16.2".into()),
        project: Some("web-shop".into()),
        args: Some(vec!["-scheme".into(), "Shop".into(), "build".into()]),
        changed_scripts: Some(vec!["Package.swift".into()]),
        scripts_digest: Some("a".repeat(64)),
        sandboxed: Some(true),
        longest: Some(Grant::Always),
        asked_at: 1_766_000_000,
        waits_for: 120,
    };
    let val = serde_json::to_value(&run_ask).unwrap();
    assert_eq!(val["profileId"], "client-a");
    assert_eq!(val["kind"], "run");
    assert_eq!(val["toolId"], "apple/xcodebuild");
    assert_eq!(val["toolName"], "xcodebuild");
    assert_eq!(val["changedScripts"], serde_json::json!(["Package.swift"]));
    assert_eq!(val["sandboxed"], true);
    assert_eq!(val["longest"], "always");
    assert_eq!(val["askedAt"], 1_766_000_000);
    assert_eq!(val["waitsFor"], 120);
    assert_eq!(serde_json::from_value::<ToolAsk>(val).unwrap(), run_ask);

    let no_cage_enable = ToolAsk {
        id: "ask-2".into(),
        profile_id: "client-a".into(),
        kind: ToolAskKind::Enable,
        tool_id: "blender/Blender".into(),
        tool_name: "Blender".into(),
        version: None,
        project: None,
        args: None,
        changed_scripts: None,
        scripts_digest: None,
        sandboxed: None,
        longest: None,
        asked_at: 1_766_000_050,
        waits_for: 120,
    };
    let val = serde_json::to_value(&no_cage_enable).unwrap();
    let obj = val.as_object().unwrap();
    assert_eq!(val["kind"], "enable");
    assert!(obj.contains_key("longest"), "longest must always be present");
    assert!(val["longest"].is_null(), "None longest must serialize as null");
    assert!(!obj.contains_key("version"));
    assert!(!obj.contains_key("project"));
    assert!(!obj.contains_key("args"));
    assert!(!obj.contains_key("changedScripts"));
    assert!(!obj.contains_key("sandboxed"));
    assert_eq!(serde_json::from_value::<ToolAsk>(val).unwrap(), no_cage_enable);
}

#[test]
fn tool_run_and_results_serialize_in_camel_case() {
    for result in [
        ToolRunResult::Succeeded,
        ToolRunResult::Failed,
        ToolRunResult::Denied,
        ToolRunResult::Stopped,
        ToolRunResult::TimedOut,
    ] {
        assert_eq!(ToolRunResult::parse(result.as_str()), Some(result));
        let json = serde_json::to_string(&result).unwrap();
        assert_eq!(json, format!("\"{}\"", result.as_str()));
    }
    assert_eq!(ToolRunResult::parse("timed_out"), None);

    let timed_out = ToolRun {
        id: "r2".into(),
        tool_name: "xcodebuild".into(),
        project: "web-shop".into(),
        args: vec!["-scheme".into(), "Shop".into(), "archive".into()],
        at: 1_766_000_100,
        duration_ms: Some(300_000),
        result: ToolRunResult::TimedOut,
        allowed_by: Some(AllowedBy::Once),
    };
    let val = serde_json::to_value(&timed_out).unwrap();
    assert_eq!(val["toolName"], "xcodebuild");
    assert_eq!(val["durationMs"], 300_000);
    assert_eq!(val["result"], "timedOut");
    assert_eq!(val["allowedBy"], "once");
    assert_eq!(serde_json::from_value::<ToolRun>(val).unwrap(), timed_out);

    let denied = ToolRun {
        id: "r4".into(),
        tool_name: "Simulator".into(),
        project: "web-shop".into(),
        args: vec!["boot".into()],
        at: 1_766_000_200,
        duration_ms: None,
        result: ToolRunResult::Denied,
        allowed_by: None,
    };
    let val = serde_json::to_value(&denied).unwrap();
    let obj = val.as_object().unwrap();
    assert!(!obj.contains_key("durationMs"));
    assert!(!obj.contains_key("allowedBy"));
    assert_eq!(serde_json::from_value::<ToolRun>(val).unwrap(), denied);
}

#[test]
fn custom_tool_validation_enforces_plain_names_clean_paths_and_custom_id() {
    let ok = CustomTool::new(CustomToolKind::Sdk, "vendor-sdk", "/opt/sdks/vendor").unwrap();
    assert_eq!(ok.id, "custom/vendor-sdk");
    assert_eq!(
        serde_json::to_value(&ok).unwrap()["kind"],
        serde_json::json!("sdk")
    );
    assert!(CustomTool::new(CustomToolKind::Program, "g++", "/opt/bin/g++").is_ok());
    assert!(CustomTool::new(CustomToolKind::Program, "_tool3.13", "/opt/bin/foo..bar").is_ok());

    let overlong = "a".repeat(CUSTOM_TOOL_NAME_MAX + 1);
    for bad_name in [
        "   ",
        "bad/name",
        "..",
        ".hidden",
        "-leading-dash",
        "has space",
        "bad;cmd",
        "bad\nname",
        overlong.as_str(),
    ] {
        assert_eq!(
            CustomTool::new(CustomToolKind::Program, bad_name, "/opt/bin/x"),
            Err(CustomToolError::InvalidName),
            "name {bad_name:?} must be rejected"
        );
    }

    for bad_path in [
        "",
        "relative/bin/x",
        "~/bin/x",
        "/opt/bin/../etc/passwd",
        "/..",
        "/opt/lib\0bad",
    ] {
        assert_eq!(
            CustomTool::new(CustomToolKind::Library, "libs", bad_path),
            Err(CustomToolError::InvalidPath),
            "path {bad_path:?} must be rejected"
        );
    }

    // Direct struct validation also rejects untrimmed fields and non-matching / colliding ids.
    assert_eq!(
        CustomTool {
            id: "custom/packer".into(),
            kind: CustomToolKind::Program,
            name: " packer".into(),
            path: "/opt/bin/packer".into(),
        }
        .validate(),
        Err(CustomToolError::InvalidName)
    );
    assert_eq!(
        CustomTool {
            id: "custom/packer".into(),
            kind: CustomToolKind::Program,
            name: "packer".into(),
            path: "/opt/bin/packer ".into(),
        }
        .validate(),
        Err(CustomToolError::InvalidPath)
    );
    for bad_id in ["custom/\x1b", "apple/xcodebuild", "custom/other"] {
        assert_eq!(
            CustomTool {
                id: bad_id.into(),
                kind: CustomToolKind::Program,
                name: "packer".into(),
                path: "/opt/bin/packer".into(),
            }
            .validate(),
            Err(CustomToolError::InvalidId),
            "id {bad_id:?} must be rejected"
        );
    }
}

#[test]
fn permissions_state_combines_subjects_and_host_local_custom_tools() {
    let mut state = PermissionsState::default();
    let subject = profile_subject("work");
    assert!(state.is_empty());

    // Empty custom_tools is omitted on disk so plain Permissions JSON matches.
    state.set(
        &subject,
        "tool:rust/cargo",
        Permission {
            enabled: true,
            grant: Grant::Always,
        },
    );
    let raw = serde_json::to_string(&state).unwrap();
    assert!(!raw.contains("custom_tools"), "{raw}");

    let tool = CustomTool::new(CustomToolKind::Program, "packer", "/opt/tools/bin/packer").unwrap();
    state.add_custom_tool(&subject, tool.clone()).unwrap();
    state.set(
        &subject,
        &tool_capability(&tool.id),
        Permission {
            enabled: true,
            grant: Grant::Always,
        },
    );
    assert_eq!(state.custom_tools(&subject), std::slice::from_ref(&tool));

    // Replacing by id updates path in place without duplicating.
    let updated = CustomTool::new(CustomToolKind::Program, "packer", "/usr/local/bin/packer").unwrap();
    state.add_custom_tool(&subject, updated.clone()).unwrap();
    assert_eq!(state.custom_tools(&subject), std::slice::from_ref(&updated));

    // Removing the custom tool also drops its stored permission grant.
    assert!(state.remove_custom_tool(&subject, &tool.id));
    assert!(!state.remove_custom_tool(&subject, &tool.id));
    assert!(state.custom_tools(&subject).is_empty());
    assert_eq!(
        state.get(&subject, &tool_capability(&tool.id)),
        Permission::default()
    );

    // Round-trip through JSON and forget_subject clears everything.
    let json = serde_json::to_string(&state).unwrap();
    assert_eq!(serde_json::from_str::<PermissionsState>(&json).unwrap(), state);
    assert!(state.forget_subject(&subject));
    assert!(!state.forget_subject(&subject));
    assert!(state.is_empty());
}
