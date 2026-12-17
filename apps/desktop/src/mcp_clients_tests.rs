use std::fs;
#[cfg(unix)]
use std::os::unix::fs::{PermissionsExt, symlink};

use serde_json::{Value, json};

use super::*;

fn test_roots(tmp: &Path) -> DetectionRoots {
    let home = tmp.join("home");
    let apps = tmp.join("Applications");
    let bins = tmp.join("bin");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&apps).unwrap();
    fs::create_dir_all(&bins).unwrap();
    DetectionRoots {
        home,
        app_roots: vec![apps],
        bin_dirs: vec![bins],
    }
}

#[test]
fn atomic_merge_preserves_sibling_keys_and_is_idempotent_across_all_clients() {
    let tmp = tempfile::tempdir().unwrap();
    let roots = test_roots(tmp.path());
    let cli = "/Applications/anclav.app/Contents/MacOS/anclav";

    // Pre-populate each client's config with unrelated top-level keys and sibling MCP servers.
    let claude_desktop_path = roots.home.join(CLIENTS[0].rel_config);
    fs::create_dir_all(claude_desktop_path.parent().unwrap()).unwrap();
    fs::write(
        &claude_desktop_path,
        serde_json::to_string_pretty(&json!({
            "globalShortcut": "Cmd+Space",
            "mcpServers": {
                "filesystem": { "command": "npx", "args": ["-y", "fs-server"] }
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let opencode_path = roots.home.join(CLIENTS[2].rel_config);
    fs::create_dir_all(opencode_path.parent().unwrap()).unwrap();
    fs::write(
        &opencode_path,
        serde_json::to_string_pretty(&json!({
            "theme": "dark",
            "mcp": {
                "other": { "type": "local", "command": ["other-mcp"] }
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let claude_code_path = roots.home.join(CLIENTS[3].rel_config);
    fs::write(
        &claude_code_path,
        serde_json::to_string_pretty(&json!({
            "numStartups": 42,
            "mcpServers": {
                "linear": { "type": "stdio", "command": "linear-mcp", "args": [] }
            }
        }))
        .unwrap(),
    )
    .unwrap();

    // Install all 4 clients (Cursor starts with no config file at all).
    for id in ["claude_desktop", "cursor", "opencode", "claude_code"] {
        let views = install_in(&roots, id, cli).unwrap();
        let entry = views.iter().find(|v| v.id == id).unwrap();
        assert!(entry.installed, "{id} should be installed");
        assert!(entry.detected, "{id} should be detected");

        // Second install is idempotent.
        let again = install_in(&roots, id, cli).unwrap();
        assert!(again.iter().find(|v| v.id == id).unwrap().installed);
    }

    // Verify Claude Desktop schema, sibling preservation, and 0o600 permissions.
    let cd: Value = serde_json::from_str(&fs::read_to_string(&claude_desktop_path).unwrap()).unwrap();
    assert_eq!(cd["globalShortcut"], json!("Cmd+Space"));
    assert_eq!(cd["mcpServers"]["filesystem"]["command"], json!("npx"));
    assert_eq!(
        cd["mcpServers"]["anclav"],
        json!({ "command": cli, "args": ["mcp"] })
    );
    #[cfg(unix)]
    assert_eq!(
        fs::metadata(&claude_desktop_path).unwrap().permissions().mode() & 0o777,
        0o600
    );

    // Verify Cursor created fresh file with standard schema.
    let cursor_path = roots.home.join(CLIENTS[1].rel_config);
    let cur: Value = serde_json::from_str(&fs::read_to_string(&cursor_path).unwrap()).unwrap();
    assert_eq!(
        cur["mcpServers"]["anclav"],
        json!({ "command": cli, "args": ["mcp"] })
    );

    // Verify OpenCode exact schema + sibling preservation.
    let oc: Value = serde_json::from_str(&fs::read_to_string(&opencode_path).unwrap()).unwrap();
    assert_eq!(oc["theme"], json!("dark"));
    assert_eq!(oc["mcp"]["other"]["command"], json!(["other-mcp"]));
    assert_eq!(
        oc["mcp"]["anclav"],
        json!({ "type": "local", "command": [cli, "mcp"], "enabled": true })
    );

    // Verify Claude Code schema + sibling preservation.
    let cc: Value = serde_json::from_str(&fs::read_to_string(&claude_code_path).unwrap()).unwrap();
    assert_eq!(cc["numStartups"], json!(42));
    assert_eq!(cc["mcpServers"]["linear"]["command"], json!("linear-mcp"));
    assert_eq!(
        cc["mcpServers"]["anclav"],
        json!({ "type": "stdio", "command": cli, "args": ["mcp"] })
    );

    // Uninstall removes ONLY `anclav` and preserves every sibling key/server, idempotently.
    for id in ["claude_desktop", "cursor", "opencode", "claude_code"] {
        let views = uninstall_in(&roots, id).unwrap();
        assert!(!views.iter().find(|v| v.id == id).unwrap().installed);
        let again = uninstall_in(&roots, id).unwrap();
        assert!(!again.iter().find(|v| v.id == id).unwrap().installed);
    }

    let desktop_after: Value =
        serde_json::from_str(&fs::read_to_string(&claude_desktop_path).unwrap()).unwrap();
    assert_eq!(desktop_after["globalShortcut"], json!("Cmd+Space"));
    assert_eq!(desktop_after["mcpServers"]["filesystem"]["command"], json!("npx"));
    assert!(desktop_after["mcpServers"].get("anclav").is_none());

    let opencode_after: Value = serde_json::from_str(&fs::read_to_string(&opencode_path).unwrap()).unwrap();
    assert_eq!(opencode_after["theme"], json!("dark"));
    assert_eq!(opencode_after["mcp"]["other"]["command"], json!(["other-mcp"]));
    assert!(opencode_after["mcp"].get("anclav").is_none());

    let code_after: Value = serde_json::from_str(&fs::read_to_string(&claude_code_path).unwrap()).unwrap();
    assert_eq!(code_after["numStartups"], json!(42));
    assert_eq!(code_after["mcpServers"]["linear"]["command"], json!("linear-mcp"));
    assert!(code_after["mcpServers"].get("anclav").is_none());
}

#[test]
fn rejects_corrupt_json_and_non_object_sections_without_clobbering() {
    let tmp = tempfile::tempdir().unwrap();
    let roots = test_roots(tmp.path());
    let cursor_path = roots.home.join(CLIENTS[1].rel_config);
    fs::create_dir_all(cursor_path.parent().unwrap()).unwrap();

    // Corrupt JSON must fail both install and uninstall without altering file bytes.
    let corrupt = "{ not valid json // user comment";
    fs::write(&cursor_path, corrupt).unwrap();
    assert!(install_in(&roots, "cursor", "/usr/local/bin/anclav").is_err());
    assert!(uninstall_in(&roots, "cursor").is_err());
    assert_eq!(fs::read_to_string(&cursor_path).unwrap(), corrupt);

    // Non-object root (JSON array) must fail without clobbering.
    let array_root = "[1, 2, 3]";
    fs::write(&cursor_path, array_root).unwrap();
    assert!(install_in(&roots, "cursor", "/usr/local/bin/anclav").is_err());
    assert_eq!(fs::read_to_string(&cursor_path).unwrap(), array_root);

    // Non-object `mcpServers` field must fail without clobbering.
    let bad_section = r#"{"mcpServers": ["unexpected"]}"#;
    fs::write(&cursor_path, bad_section).unwrap();
    assert!(install_in(&roots, "cursor", "/usr/local/bin/anclav").is_err());
    assert!(uninstall_in(&roots, "cursor").is_err());
    assert_eq!(fs::read_to_string(&cursor_path).unwrap(), bad_section);
}

#[test]
fn rejects_unknown_client_ids() {
    let tmp = tempfile::tempdir().unwrap();
    let roots = test_roots(tmp.path());
    for bad in ["", "vscode", "../etc/passwd", "claude-desktop", "all"] {
        let err = install_in(&roots, bad, "/usr/local/bin/anclav").unwrap_err();
        assert_eq!(err.code, Code::Internal, "install bad={bad:?}");
        let err = uninstall_in(&roots, bad).unwrap_err();
        assert_eq!(err.code, Code::Internal, "uninstall bad={bad:?}");
    }
}

#[cfg(unix)]
#[test]
fn rejects_symlinks_escaping_home_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let roots = test_roots(tmp.path());

    // Outside file linked directly as ~/.claude.json must be refused without reading or writing.
    let outside = tmp.path().join("outside-secret.json");
    fs::write(&outside, r#"{"keep":true}"#).unwrap();
    symlink(&outside, roots.home.join(".claude.json")).unwrap();
    assert!(install_in(&roots, "claude_code", "/usr/local/bin/anclav").is_err());
    assert!(uninstall_in(&roots, "claude_code").is_err());
    assert_eq!(fs::read_to_string(&outside).unwrap(), r#"{"keep":true}"#);

    // Symlinked parent directory escaping home must also be refused.
    let outside_dir = tmp.path().join("outside-cursor");
    fs::create_dir_all(&outside_dir).unwrap();
    symlink(&outside_dir, roots.home.join(".cursor")).unwrap();
    assert!(install_in(&roots, "cursor", "/usr/local/bin/anclav").is_err());
    assert!(!outside_dir.join("mcp.json").exists());

    // Dangling symlink at config path must be refused.
    let dangling = roots.home.join(".config/opencode");
    fs::create_dir_all(&dangling).unwrap();
    symlink(
        tmp.path().join("does-not-exist.json"),
        dangling.join("opencode.json"),
    )
    .unwrap();
    assert!(install_in(&roots, "opencode", "/usr/local/bin/anclav").is_err());
}

#[test]
fn detects_clients_via_app_bundles_and_fixed_bins() {
    let tmp = tempfile::tempdir().unwrap();
    let roots = test_roots(tmp.path());

    let before = list_in(&roots);
    assert_eq!(before.len(), 4);
    assert!(before.iter().all(|c| !c.detected && !c.installed));

    fs::create_dir(roots.app_roots[0].join("Cursor.app")).unwrap();
    fs::write(roots.bin_dirs[0].join("claude"), "#!/bin/sh\n").unwrap();

    let after = list_in(&roots);
    assert!(after.iter().find(|c| c.id == "cursor").unwrap().detected);
    assert!(after.iter().find(|c| c.id == "claude_code").unwrap().detected);
    assert!(!after.iter().find(|c| c.id == "claude_desktop").unwrap().detected);
    assert!(!after.iter().find(|c| c.id == "opencode").unwrap().detected);
}

fn core_with_cli(tmp: &Path, cli: PathBuf) -> crate::core::Core {
    let layout = Layout::new(tmp.join("data"));
    let vault = anclav_store_fs::Vault::for_tests(&layout, anclav_store_fs::ProgramDirs::only(Vec::new()));
    crate::core::Core::new(layout, vault, PathBuf::new(), cli)
}

#[test]
fn install_refuses_a_temporary_cli_and_writes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let roots = test_roots(tmp.path());
    let translocated =
        PathBuf::from("/private/var/folders/xx/yy/T/AppTranslocation/1/d/anclav.app/Contents/MacOS/anclav");
    let core = core_with_cli(tmp.path(), translocated);
    let err = install_for(&core, &roots, "claude_code").unwrap_err();
    assert_eq!(err.code, Code::ExternalApp);
    assert_eq!(err.params.get("why").map(String::as_str), Some("appTranslocated"));
    assert!(!roots.home.join(".claude.json").exists());
    assert!(!core.settings().unwrap().mcp_enabled);

    let mut core = core_with_cli(tmp.path(), tmp.path().join("cli"));
    fs::write(&core.cli, "").unwrap();
    core.temporary = Some(crate::core::TemporaryPlace::AppImage(
        anclav_store_fs::TemporaryCause::SharedFolder,
    ));
    let err = install_for(&core, &roots, "cursor").unwrap_err();
    assert_eq!(err.params.get("why").map(String::as_str), Some("appImageShared"));
    assert!(!roots.home.join(".cursor/mcp.json").exists());
    core.temporary = None;
    install_for(&core, &roots, "cursor").unwrap();
    assert!(core.settings().unwrap().mcp_enabled);
}

#[test]
fn a_large_claude_code_config_installs() {
    let tmp = tempfile::tempdir().unwrap();
    let roots = test_roots(tmp.path());
    let history = "x".repeat(2 * 1024 * 1024);
    let path = roots.home.join(".claude.json");
    fs::write(
        &path,
        json!({ "projects": { "/p": { "history": history } } }).to_string(),
    )
    .unwrap();
    install_in(&roots, "claude_code", "/usr/local/bin/anclav").unwrap();
    let root: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(root["mcpServers"]["anclav"]["command"], "/usr/local/bin/anclav");
    assert_eq!(
        root["projects"]["/p"]["history"].as_str().map(str::len),
        Some(2 * 1024 * 1024)
    );
}

#[cfg(unix)]
#[test]
fn a_symlinked_config_stays_a_link_and_its_target_gets_the_entry() {
    let tmp = tempfile::tempdir().unwrap();
    let roots = test_roots(tmp.path());
    let dotfiles = roots.home.join("dotfiles/cursor-mcp.json");
    fs::create_dir_all(dotfiles.parent().unwrap()).unwrap();
    fs::write(&dotfiles, r#"{"mcpServers":{"other":{"command":"x"}}}"#).unwrap();
    fs::create_dir_all(roots.home.join(".cursor")).unwrap();
    let link = roots.home.join(".cursor/mcp.json");
    symlink(&dotfiles, &link).unwrap();

    install_in(&roots, "cursor", "/usr/local/bin/anclav").unwrap();
    assert!(fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
    let root: Value = serde_json::from_str(&fs::read_to_string(&dotfiles).unwrap()).unwrap();
    assert_eq!(root["mcpServers"]["anclav"]["command"], "/usr/local/bin/anclav");
    assert_eq!(root["mcpServers"]["other"]["command"], "x");
    assert!(
        list_in(&roots)
            .iter()
            .find(|c| c.id == "cursor")
            .unwrap()
            .installed
    );
}

#[test]
fn refresh_repoints_only_installed_entries_and_keeps_their_other_fields() {
    let tmp = tempfile::tempdir().unwrap();
    let roots = test_roots(tmp.path());
    let stale = "/tmp/.mount_anclavAbC/usr/bin/anclav";
    install_in(&roots, "claude_code", stale).unwrap();
    install_in(&roots, "opencode", stale).unwrap();
    let claude = roots.home.join(".claude.json");
    let mut root: Value = serde_json::from_str(&fs::read_to_string(&claude).unwrap()).unwrap();
    root["mcpServers"]["anclav"]["env"] = json!({ "K": "v" });
    fs::write(&claude, root.to_string()).unwrap();

    let lasting = PathBuf::from("/home/me/.local/share/anclav/cli");
    let fix = |command: &Path| crate::integrations::fix_for(command, Some(&lasting));
    assert!(refresh_in(&roots.home, &fix).changed);
    assert!(
        !refresh_in(&roots.home, &fix).changed,
        "nothing stale left: nothing written"
    );
    let root: Value = serde_json::from_str(&fs::read_to_string(&claude).unwrap()).unwrap();
    assert_eq!(
        root["mcpServers"]["anclav"]["command"],
        "/home/me/.local/share/anclav/cli"
    );
    assert_eq!(root["mcpServers"]["anclav"]["env"]["K"], "v");
    assert_eq!(root["mcpServers"]["anclav"]["args"], json!(["mcp"]));
    let opencode: Value =
        serde_json::from_str(&fs::read_to_string(roots.home.join(".config/opencode/opencode.json")).unwrap())
            .unwrap();
    assert_eq!(
        opencode["mcp"]["anclav"]["command"],
        json!(["/home/me/.local/share/anclav/cli", "mcp"])
    );
    assert!(
        !roots.home.join(".cursor/mcp.json").exists(),
        "not installed: untouched"
    );
}
