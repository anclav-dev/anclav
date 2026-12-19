#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use serde_json::Value;
use tempfile::TempDir;

use super::*;

fn expect_write(action: FileAction) -> Vec<u8> {
    let FileAction::Write(bytes) = action else {
        unreachable!("expected FileAction::Write, got {action:?}");
    };
    bytes
}

#[test]
fn claude_json_preserves_projects_and_other_mcp_servers_across_toggle() {
    let initial = br#"{
  "projects": { "/home/dev/work/app": { "hasTrustDialogAccepted": true } },
  "mcpServers": { "other": { "command": "npx" } }
}
"#;
    let enabled = update_claude_json(Some(initial), true).unwrap().unwrap();
    let parsed: Value = serde_json::from_slice(&enabled).unwrap();
    assert_eq!(
        parsed["projects"]["/home/dev/work/app"]["hasTrustDialogAccepted"],
        true
    );
    assert_eq!(parsed["mcpServers"]["other"]["command"], "npx");
    assert_eq!(parsed["mcpServers"][SERVER_NAME]["type"], "stdio");
    assert_eq!(parsed["mcpServers"][SERVER_NAME]["command"], SERVER_COMMAND);

    // Idempotent when already present.
    assert!(update_claude_json(Some(&enabled), true).unwrap().is_none());

    // Disabling removes only our server and preserves user data.
    let disabled = update_claude_json(Some(&enabled), false).unwrap().unwrap();
    let parsed: Value = serde_json::from_slice(&disabled).unwrap();
    assert_eq!(
        parsed["projects"]["/home/dev/work/app"]["hasTrustDialogAccepted"],
        true
    );
    assert_eq!(parsed["mcpServers"]["other"]["command"], "npx");
    assert!(parsed["mcpServers"].get(SERVER_NAME).is_none());

    // Disabling on a missing file does nothing.
    assert!(update_claude_json(None, false).unwrap().is_none());
}

#[test]
fn opencode_json_preserves_providers_and_removes_file_when_empty() {
    let only_ours = expect_write(update_opencode_json(None, true).unwrap());
    let parsed: Value = serde_json::from_slice(&only_ours).unwrap();
    assert_eq!(parsed["mcp"][SERVER_NAME]["type"], "local");
    assert_eq!(parsed["mcp"][SERVER_NAME]["command"][0], SERVER_COMMAND);
    assert_eq!(parsed["mcp"][SERVER_NAME]["enabled"], true);
    assert_eq!(
        update_opencode_json(Some(&only_ours), true).unwrap(),
        FileAction::Unchanged
    );
    assert_eq!(
        update_opencode_json(Some(&only_ours), false).unwrap(),
        FileAction::Remove
    );

    let with_provider = br#"{
  "$schema": "https://opencode.ai/config.json",
  "providers": { "my-api": { "name": "my-api" } }
}
"#;
    let combined = expect_write(update_opencode_json(Some(with_provider), true).unwrap());
    let back = expect_write(update_opencode_json(Some(&combined), false).unwrap());
    let parsed: Value = serde_json::from_slice(&back).unwrap();
    assert_eq!(parsed["providers"]["my-api"]["name"], "my-api");
    assert!(parsed.get("mcp").is_none());
}

#[test]
fn toml_mcp_preserves_endpoints_and_comments_and_removes_empty_file() {
    let only_ours = expect_write(update_toml_mcp(None, true, "codex").unwrap());
    let text = String::from_utf8(only_ours.clone()).unwrap();
    assert!(text.contains("[mcp_servers.computer-tools]"), "{text}");
    assert!(!SERVER_NAME.contains("anclav") && !SERVER_COMMAND.contains("anclav"));
    assert!(
        text.contains(&format!("command = \"{SERVER_COMMAND}\"")),
        "{text}"
    );
    assert_eq!(
        update_toml_mcp(Some(&only_ours), true, "codex").unwrap(),
        FileAction::Unchanged
    );
    assert_eq!(
        update_toml_mcp(Some(&only_ours), false, "codex").unwrap(),
        FileAction::Remove
    );

    let with_endpoints =
        b"# keep comment\ncheck_for_update_on_startup = false\n\n[analytics]\nenabled = false\n";
    let combined = expect_write(update_toml_mcp(Some(with_endpoints), true, "codex").unwrap());
    let combined_text = String::from_utf8(combined.clone()).unwrap();
    assert!(combined_text.contains("# keep comment"));
    assert!(combined_text.contains("[analytics]"));
    assert!(combined_text.contains("[mcp_servers.computer-tools]"));

    let restored = expect_write(update_toml_mcp(Some(&combined), false, "codex").unwrap());
    let restored_text = String::from_utf8(restored).unwrap();
    assert!(restored_text.contains("# keep comment"));
    assert!(restored_text.contains("[analytics]"));
    assert!(!restored_text.contains("computer-tools"));
}

#[test]
fn sync_in_registers_and_unregisters_all_four_harnesses() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("root");
    let home = tmp.path().join("home/dev");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&home).unwrap();

    // Disabling on a fresh machine creates nothing.
    sync_in(&root, &home, None, false).unwrap();
    assert!(!home.join(".claude.json").exists());
    assert!(!root.join("etc/codex/config.toml").exists());
    assert!(!root.join("etc/opencode/opencode.json").exists());
    assert!(!root.join("etc/kimi-code/config.toml").exists());

    // Enabling registers all four.
    sync_in(&root, &home, None, true).unwrap();
    assert!(
        fs::read_to_string(home.join(".claude.json"))
            .unwrap()
            .contains(SERVER_COMMAND)
    );
    assert!(
        fs::read_to_string(root.join("etc/codex/config.toml"))
            .unwrap()
            .contains(SERVER_COMMAND)
    );
    assert!(
        fs::read_to_string(root.join("etc/opencode/opencode.json"))
            .unwrap()
            .contains(SERVER_COMMAND)
    );
    assert!(
        fs::read_to_string(root.join("etc/kimi-code/config.toml"))
            .unwrap()
            .contains(SERVER_COMMAND)
    );

    // Disabling removes all entries cleanly.
    sync_in(&root, &home, None, false).unwrap();
    assert!(
        !fs::read_to_string(home.join(".claude.json"))
            .unwrap()
            .contains(SERVER_NAME)
    );
    assert!(!root.join("etc/codex/config.toml").exists());
    assert!(!root.join("etc/opencode/opencode.json").exists());
    assert!(!root.join("etc/kimi-code/config.toml").exists());
}

#[test]
fn multi_account_claude_slot_is_wired_and_cleaned_even_when_primary_is_malformed() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("root");
    let home = tmp.path().join("home/dev");
    let slot2 = home.join(Harness::ClaudeCode.accounts_dir()).join("2");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&slot2).unwrap();

    // Primary ~/.claude.json is corrupt; slot 2 still gets wired on enable.
    fs::write(home.join(".claude.json"), b"{not valid json").unwrap();
    assert!(sync_in(&root, &home, None, true).is_err());
    let slot2_file = slot2.join(".claude.json");
    assert!(fs::read_to_string(&slot2_file).unwrap().contains(SERVER_COMMAND));

    // And slot 2 is still cleaned on disable even while primary remains malformed.
    assert!(sync_in(&root, &home, None, false).is_err());
    assert!(!fs::read_to_string(&slot2_file).unwrap().contains(SERVER_NAME));
}

#[test]
fn serialized_wiring_state_never_resurrects_disabled_mcp_entry_on_endpoint_rewrite() {
    use std::sync::{Arc, Mutex, PoisonError};

    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("root");
    let home = tmp.path().join("home/dev");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&home).unwrap();

    let state = Arc::new(Mutex::new(HarnessWiringState::new(Vec::new())));
    // Start with computer tools enabled.
    {
        let mut guard = state.lock().unwrap_or_else(PoisonError::into_inner);
        guard.set_computer_tools_with(true, |en| {
            sync_in(&root, &home, None, en).unwrap();
        });
    }
    assert!(root.join("etc/codex/config.toml").exists());

    // Simulate concurrent endpoint rewrite and toggle-off under the shared lock.
    let (s1, r1, h1) = (Arc::clone(&state), root.clone(), home.clone());
    let writer = std::thread::spawn(move || {
        for _ in 0..20 {
            let guard = s1.lock().unwrap_or_else(PoisonError::into_inner);
            guard.reapply_with(
                |_| {
                    let _ = fs::remove_file(r1.join("etc/codex/config.toml"));
                },
                |en| {
                    sync_in(&r1, &h1, None, en).unwrap();
                },
            );
        }
    });
    {
        let mut guard = state.lock().unwrap_or_else(PoisonError::into_inner);
        guard.set_computer_tools_with(false, |en| {
            sync_in(&root, &home, None, en).unwrap();
        });
    }
    writer.join().unwrap();

    // After toggle-off and all concurrent rewrites finish, MCP must stay disabled.
    assert!(!state.lock().unwrap().is_computer_tools_enabled());
    assert!(!root.join("etc/codex/config.toml").exists());
    assert!(
        !fs::read_to_string(home.join(".claude.json"))
            .unwrap()
            .contains(SERVER_NAME)
    );
}
