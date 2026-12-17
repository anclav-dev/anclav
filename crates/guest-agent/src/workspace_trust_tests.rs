use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

use serde_json::{Value, json};

use super::*;

fn all_targets() -> InstalledTrustTargets {
    InstalledTrustTargets::ALL
}

#[test]
fn refuses_root_home_nested_symlinks_and_non_home_paths() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("alice");
    let work = home.join("work");
    let proj = work.join("app");
    let nested = proj.join("sub");
    fs::create_dir_all(&nested).unwrap();

    // Root, $HOME, ~/work, nested subdir, relative, dot-prefix, non-work paths are all hard-refused.
    for bad in [
        Path::new("/").to_path_buf(),
        home.clone(),
        work.clone(),
        nested,
        Path::new("work/app").to_path_buf(),
        work.join(".hidden"),
        home.join("other/app"),
        work.join("../other"),
    ] {
        assert!(
            validate_project_under_home(&home, &bad).is_err(),
            "should refuse {}",
            bad.display()
        );
    }

    // Strict guest-home validator refuses /root and non-/home/<user> paths.
    assert!(validate_guest_project_path(Path::new("/root"), Path::new("/root/work/app")).is_err());
    assert!(validate_guest_project_path(Path::new("/tmp/alice"), Path::new("/tmp/alice/work/app")).is_err());
    assert!(validate_guest_project_path(Path::new("/"), Path::new("/work/app")).is_err());

    // Symlinked project directory is refused.
    let target = dir.path().join("outside");
    fs::create_dir_all(&target).unwrap();
    let linked = work.join("linked");
    symlink(&target, &linked).unwrap();
    assert!(validate_project_under_home(&home, &linked).is_err());

    // Real ~/work/<single_segment> succeeds.
    assert_eq!(
        validate_project_under_home(&home, &proj).unwrap(),
        proj.to_string_lossy()
    );
}

#[test]
fn pre_trusts_all_four_harnesses_idempotently_and_preserves_existing_settings() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("dev");
    let proj = home.join("work/my-app");
    fs::create_dir_all(&proj).unwrap();

    // Seed existing configs to ensure user settings are preserved.
    fs::write(
        home.join(".claude.json"),
        r#"{"oauthAccount":{"emailAddress":"dev@example.com"},"projects":{"/other":{"hasTrustDialogAccepted":false}}}"#,
    )
    .unwrap();
    fs::create_dir_all(home.join(".codex")).unwrap();
    fs::write(home.join(".codex/config.toml"), "model = \"gpt-5\"\n").unwrap();
    fs::create_dir_all(home.join(".copilot")).unwrap();
    fs::write(
        home.join(".copilot/config.json"),
        r#"{"last_logged_in_user":{"login":"octo"},"trusted_folders":["/existing"]}"#,
    )
    .unwrap();

    let proj_str = proj.to_string_lossy().into_owned();
    trust_project_for_targets(&home, &proj, None, all_targets()).unwrap();

    // Claude Code
    let claude: Value =
        serde_json::from_str(&fs::read_to_string(home.join(".claude.json")).unwrap()).unwrap();
    assert_eq!(claude["oauthAccount"]["emailAddress"], "dev@example.com");
    assert_eq!(claude["projects"][&proj_str]["hasTrustDialogAccepted"], true);
    assert_eq!(claude["projects"]["/other"]["hasTrustDialogAccepted"], false);
    assert_eq!(
        fs::metadata(home.join(".claude.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );

    // Codex
    let codex = fs::read_to_string(home.join(".codex/config.toml")).unwrap();
    assert!(codex.contains("model = \"gpt-5\""));
    assert!(codex.contains(&format!("[projects.\"{proj_str}\"]\ntrust_level = \"trusted\"")));

    // Kimi
    let kimi = fs::read_to_string(home.join(".kimi-code/config.toml")).unwrap();
    assert!(kimi.contains("[workspace]"));
    assert!(kimi.contains(&format!("trusted_paths = [\"{proj_str}\"]")));

    // Copilot
    let copilot: Value =
        serde_json::from_str(&fs::read_to_string(home.join(".copilot/config.json")).unwrap()).unwrap();
    assert_eq!(copilot["last_logged_in_user"]["login"], "octo");
    assert_eq!(copilot["trustedFolders"], json!([proj_str]));
    assert_eq!(copilot["trusted_folders"], json!(["/existing", proj_str]));

    // Second run is a clean idempotent no-op.
    let claude_before = fs::read_to_string(home.join(".claude.json")).unwrap();
    let codex_before = fs::read_to_string(home.join(".codex/config.toml")).unwrap();
    let kimi_before = fs::read_to_string(home.join(".kimi-code/config.toml")).unwrap();
    let copilot_before = fs::read_to_string(home.join(".copilot/config.json")).unwrap();
    trust_project_for_targets(&home, &proj, None, all_targets()).unwrap();
    assert_eq!(
        fs::read_to_string(home.join(".claude.json")).unwrap(),
        claude_before
    );
    assert_eq!(
        fs::read_to_string(home.join(".codex/config.toml")).unwrap(),
        codex_before
    );
    assert_eq!(
        fs::read_to_string(home.join(".kimi-code/config.toml")).unwrap(),
        kimi_before
    );
    assert_eq!(
        fs::read_to_string(home.join(".copilot/config.json")).unwrap(),
        copilot_before
    );
}

#[test]
fn symlinked_config_file_is_refused_by_o_nofollow() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("dev");
    let proj = home.join("work/repo");
    fs::create_dir_all(&proj).unwrap();

    let decoy = dir.path().join("decoy.json");
    fs::write(&decoy, "{}").unwrap();
    symlink(&decoy, home.join(".claude.json")).unwrap();

    let targets = InstalledTrustTargets::from_bits(InstalledTrustTargets::CLAUDE);
    assert!(trust_project_for_targets(&home, &proj, None, targets).is_err());
    assert_eq!(fs::read_to_string(&decoy).unwrap(), "{}");
}

#[test]
fn detects_only_installed_harnesses() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("claude-code")).unwrap();
    fs::create_dir_all(dir.path().join("codex")).unwrap();
    let found = InstalledTrustTargets::detect_in(dir.path());
    assert!(
        found.has(InstalledTrustTargets::CLAUDE)
            && found.has(InstalledTrustTargets::CODEX)
            && !found.has(InstalledTrustTargets::KIMI)
            && !found.has(InstalledTrustTargets::COPILOT)
    );
}

#[test]
fn per_harness_isolation_still_trusts_other_harnesses_when_one_config_is_symlinked() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("dev");
    let proj = home.join("work/repo");
    fs::create_dir_all(&proj).unwrap();

    let decoy = dir.path().join("decoy.json");
    fs::write(&decoy, "{}").unwrap();
    symlink(&decoy, home.join(".claude.json")).unwrap();

    // Error from Claude symlink is returned, yet Codex/Kimi/Copilot still get trusted.
    assert!(trust_project_for_targets(&home, &proj, None, all_targets()).is_err());
    assert_eq!(fs::read_to_string(&decoy).unwrap(), "{}");

    let proj_str = proj.to_string_lossy().into_owned();
    assert!(
        fs::read_to_string(home.join(".codex/config.toml"))
            .unwrap()
            .contains(&format!("[projects.\"{proj_str}\"]"))
    );
    assert!(
        fs::read_to_string(home.join(".kimi-code/config.toml"))
            .unwrap()
            .contains(&proj_str)
    );
    assert!(
        fs::read_to_string(home.join(".copilot/config.json"))
            .unwrap()
            .contains(&proj_str)
    );
}

#[test]
fn codex_and_kimi_toml_updates_handle_comments_single_quotes_multiline_and_array_tables() {
    let p = "/home/dev/work/demo";

    // Codex: stops before [[mcp_servers]], respects single-quoted headers and trailing comments.
    let codex_with_array_table = format!(
        "[projects.'{p}'] # custom comment\nmodel = \"o4-mini\"\n\n[[mcp_servers]]\nname = \"git\"\n"
    );
    let updated_codex = String::from_utf8(
        update_codex_toml(Some(codex_with_array_table.as_bytes()), p)
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    let trust_pos = updated_codex.find("trust_level = \"trusted\"").unwrap();
    let mcp_pos = updated_codex.find("[[mcp_servers]]").unwrap();
    assert!(
        trust_pos < mcp_pos,
        "trust_level must be inserted before [[mcp_servers]]:\n{updated_codex}"
    );
    // Exact key matching: `trust_level_note` must NOT block inserting `trust_level`.
    let codex_prefix_key = format!("[projects.\"{p}\"]\ntrust_level_note = \"x\"\n");
    assert!(
        update_codex_toml(Some(codex_prefix_key.as_bytes()), p)
            .unwrap()
            .is_some()
    );
    // Already trusted with single-quoted header + comment: idempotent no-op.
    assert!(
        update_codex_toml(Some(updated_codex.as_bytes()), p)
            .unwrap()
            .is_none()
    );

    // Kimi: a multi-line array keeps its comments and gains the path.
    let kimi_multiline = "[workspace] # comment\ntrusted_paths = [\n  \"/home/dev/work/old\", # old\n]\n\n[[tools]]\nname = \"rg\"\n";
    let updated_kimi = String::from_utf8(
        update_kimi_toml(Some(kimi_multiline.as_bytes()), p)
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        kimi_paths(&updated_kimi),
        ["/home/dev/work/old", p],
        "{updated_kimi}"
    );
    assert!(updated_kimi.contains("# old") && updated_kimi.contains("# comment"));
    assert!(updated_kimi.contains("[[tools]]"));
    // Already present -> no-op.
    assert!(
        update_kimi_toml(Some(updated_kimi.as_bytes()), p)
            .unwrap()
            .is_none()
    );

    // Kimi: single-line trailing comma + inline comment.
    let kimi_trailing = "[workspace]\ntrusted_paths = [\"/home/dev/work/a\", ] # trailing\n";
    let updated_trailing = String::from_utf8(
        update_kimi_toml(Some(kimi_trailing.as_bytes()), p)
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(kimi_paths(&updated_trailing), ["/home/dev/work/a", p]);
    assert!(updated_trailing.ends_with("# trailing\n"), "{updated_trailing}");

    // Kimi: a `trusted_paths` that is not an array is left alone.
    let kimi_malformed = "[workspace]\ntrusted_paths = \"not-an-array\"\n";
    assert!(
        update_kimi_toml(Some(kimi_malformed.as_bytes()), p)
            .unwrap()
            .is_none()
    );
}

/// `[workspace] trusted_paths` of a Kimi config, as read back.
fn kimi_paths(text: &str) -> Vec<String> {
    let doc: toml_edit::DocumentMut = text.parse().unwrap();
    doc["workspace"]["trusted_paths"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn toml_updates_escape_odd_paths_and_leave_invalid_files_alone() {
    let odd = r#"/home/dev/work/say "hi" \ there"#;
    let codex = String::from_utf8(
        update_codex_toml(Some(b"model = \"o3\"\n"), odd)
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    let doc: toml_edit::DocumentMut = codex.parse().unwrap();
    assert_eq!(
        doc["projects"][odd]["trust_level"].as_str(),
        Some("trusted"),
        "{codex}"
    );
    assert_eq!(doc["model"].as_str(), Some("o3"));
    let kimi = String::from_utf8(update_kimi_toml(None, odd).unwrap().unwrap()).unwrap();
    assert_eq!(kimi_paths(&kimi), [odd]);

    // Whatever trust the person set stays; a file that is not TOML is not touched.
    let untrusted = format!("[projects.'{odd}']\ntrust_level = \"untrusted\"\n");
    assert!(
        update_codex_toml(Some(untrusted.as_bytes()), odd)
            .unwrap()
            .is_none()
    );
    for broken in ["[projects\n", "trusted_paths = [\n", "a = 1\na = 2\n"] {
        assert!(
            update_codex_toml(Some(broken.as_bytes()), odd).unwrap().is_none(),
            "{broken}"
        );
        assert!(
            update_kimi_toml(Some(broken.as_bytes()), odd).unwrap().is_none(),
            "{broken}"
        );
    }
}
