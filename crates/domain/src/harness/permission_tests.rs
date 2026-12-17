use super::*;

#[test]
fn permission_mode_round_trips_and_defaults_to_ask() {
    assert_eq!(PermissionMode::default(), PermissionMode::Ask);
    for mode in PermissionMode::ALL {
        assert_eq!(mode.id().parse::<PermissionMode>(), Ok(mode));
        let json = serde_json::to_string(&mode).unwrap();
        assert_eq!(json, format!("\"{}\"", mode.id()));
        assert_eq!(serde_json::from_str::<PermissionMode>(&json).unwrap(), mode);
    }
    assert!("yolo".parse::<PermissionMode>().is_err());
}

#[test]
fn harness_permissions_skips_unknown_harnesses_and_omits_default_ask() {
    let parsed: HarnessPermissions =
        serde_json::from_str(r#"{"unknown-cli":"auto","claude-code":"auto","codex":"ask"}"#).unwrap();
    assert_eq!(parsed.get(Harness::ClaudeCode), PermissionMode::Auto);
    assert_eq!(parsed.get(Harness::Codex), PermissionMode::Ask);
    let written = serde_json::to_string(&parsed).unwrap();
    assert_eq!(written, r#"{"claude-code":"auto"}"#);

    let mut perms = parsed;
    perms.set(Harness::ClaudeCode, PermissionMode::Ask);
    assert!(perms.is_empty());
}

#[test]
fn launcher_scripts_map_verified_flags_and_respect_user_overrides() {
    let mut s = String::new();
    append_launcher_exec(&mut s, "claude-code", PermissionMode::Auto, "/opt/bin/claude");
    assert!(s.contains("--permission-mode auto"));
    assert!(s.contains("--) break ;;"));
    assert!(s.contains("auth|"));
    assert!(s.contains("--dangerously-skip-permissions"));

    let mut kimi_auto = String::new();
    append_launcher_exec(&mut kimi_auto, "kimi", PermissionMode::Auto, "/opt/bin/kimi");
    assert!(kimi_auto.contains("exec /opt/bin/kimi --yolo \"$@\""));
    let mut kimi_full = String::new();
    append_launcher_exec(
        &mut kimi_full,
        "kimi",
        PermissionMode::FullAccess,
        "/opt/bin/kimi",
    );
    assert!(kimi_full.contains("exec /opt/bin/kimi --auto \"$@\""));

    let mut agy_auto = String::new();
    append_launcher_exec(&mut agy_auto, "antigravity", PermissionMode::Auto, "/opt/bin/agy");
    assert!(agy_auto.contains("exec /opt/bin/agy --mode auto \"$@\""));
    assert!(agy_auto.contains("--dangerously-skip-permissions"));
    let mut agy_full = String::new();
    append_launcher_exec(
        &mut agy_full,
        "antigravity",
        PermissionMode::FullAccess,
        "/opt/bin/agy",
    );
    assert!(agy_full.contains("exec /opt/bin/agy --dangerously-skip-permissions \"$@\""));

    let mut codex_auto = String::new();
    append_launcher_exec(&mut codex_auto, "codex", PermissionMode::Auto, "/opt/bin/codex");
    assert!(
        !codex_auto.contains("|resume|")
            && !codex_auto.contains("|fork|")
            && !codex_auto.contains("|review|")
    );
    assert!(codex_auto.contains("login|"));

    let mut cursor_auto = String::new();
    append_launcher_exec(
        &mut cursor_auto,
        "cursor",
        PermissionMode::Auto,
        "/opt/bin/cursor-agent",
    );
    assert!(cursor_auto.contains("exec /opt/bin/cursor-agent --trust \"$@\""));
    assert!(cursor_auto.contains("--trust|--yolo|"));
    assert!(!cursor_auto.contains("--auto-review"));
    assert!(!cursor_auto.contains("|resume|"));

    let mut cursor_full = String::new();
    append_launcher_exec(
        &mut cursor_full,
        "cursor",
        PermissionMode::FullAccess,
        "/opt/bin/cursor-agent",
    );
    assert!(cursor_full.contains("exec /opt/bin/cursor-agent --yolo \"$@\""));
    assert!(!cursor_full.contains("exec /opt/bin/cursor-agent --trust"));

    let mut opencode_ask = String::new();
    append_launcher_exec(
        &mut opencode_ask,
        "opencode",
        PermissionMode::Ask,
        "/opt/bin/opencode",
    );
    assert!(opencode_ask.contains("OPENCODE_PERMISSION+x"));
    assert!(opencode_ask.contains(
        r#"export OPENCODE_PERMISSION='{"edit":"ask","bash":"ask","webfetch":"ask","external_directory":"ask"}'"#
    ));

    let mut opencode = String::new();
    append_launcher_exec(
        &mut opencode,
        "opencode",
        PermissionMode::FullAccess,
        "/opt/bin/opencode",
    );
    assert!(opencode.contains("OPENCODE_PERMISSION+x"));
    assert!(opencode.contains(r#"export OPENCODE_PERMISSION='{"*":"allow"}'"#));

    for h in Harness::ALL {
        for mode in PermissionMode::ALL {
            let mut out = String::new();
            append_launcher_exec(&mut out, h.id(), mode, "/opt/bin/tool");
            assert!(out.contains("exec /opt/bin/tool"), "{h:?} {mode:?}");
            let lower = out.to_lowercase();
            assert!(!lower.contains("anclav") && !lower.contains("enclave"));
        }
    }
}
