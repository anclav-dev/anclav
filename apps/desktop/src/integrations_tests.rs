use std::fs;

use anclav_store_fs::{ProgramDirs, TemporaryCause, Vault};
use serde_json::{Value, json};

use super::*;
use crate::core::TemporaryPlace;

const MOUNT_CLI: &str = "/tmp/.mount_anclavAbC/usr/bin/anclav";

fn core(dir: &Path, cli: PathBuf) -> Core {
    let layout = Layout::new(dir.join("data"));
    let vault = Vault::for_tests(&layout, ProgramDirs::only(Vec::new()));
    Core::new(layout, vault, PathBuf::new(), cli)
}

fn read(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn only_a_dead_command_line_is_fixed() {
    let dir = tempfile::tempdir().unwrap();
    let cli = dir.path().join("cli");
    let other = dir.path().join("another-anclav-copy");
    fs::write(&cli, "").unwrap();
    fs::write(&other, "").unwrap();
    let gone = dir.path().join("gone/anclav");
    let repoint = Some(Fix::Repoint(cli.clone()));
    let lasting = |command: &Path| fix_for(command, Some(&cli));

    assert_eq!(lasting(&gone), repoint);
    assert_eq!(lasting(Path::new(MOUNT_CLI)), repoint);
    assert_eq!(
        lasting(Path::new(
            "/private/var/folders/x/T/AppTranslocation/1/d/a.app/Contents/MacOS/anclav"
        )),
        repoint
    );
    assert_eq!(lasting(&other), None, "a live copy, even one anclav wrote, stays");
    assert_eq!(lasting(&cli), None, "already right");
    for bare in ["anclav", "npx"] {
        assert_eq!(lasting(Path::new(bare)), None, "{bare} is found on PATH");
        assert_eq!(fix_for(Path::new(bare), None), None, "{bare} is never taken out");
    }

    assert_eq!(fix_for(Path::new(MOUNT_CLI), None), Some(Fix::Remove));
    assert_eq!(fix_for(&other, None), None);
}

#[test]
fn a_temporary_run_takes_out_what_names_a_dead_path_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = core(dir.path(), PathBuf::from(MOUNT_CLI));
    core.temporary = Some(TemporaryPlace::AppImage(TemporaryCause::SharedFolder));
    let home = dir.path().join("home");
    let own = dir.path().join("my-own-anclav");
    fs::write(&own, "").unwrap();
    fs::create_dir_all(home.join(".cursor")).unwrap();
    let claude = json!({ "z": 1, "mcpServers": { "anclav": { "type": "stdio", "command": MOUNT_CLI, "args": ["mcp"] } } });
    fs::write(home.join(".claude.json"), claude.to_string()).unwrap();
    let cursor = json!({ "mcpServers": { "anclav": { "command": own, "args": ["mcp"] } } }).to_string();
    fs::write(home.join(".cursor/mcp.json"), &cursor).unwrap();
    // With comments: never written, so the person is told to fix it.
    fs::create_dir_all(home.join(".config/opencode")).unwrap();
    let opencode = format!(
        "{{\n  // mine\n  \"mcp\": {{ \"anclav\": {{ \"command\": [\"{MOUNT_CLI}\", \"mcp\"], }} }},\n}}\n"
    );
    fs::write(home.join(".config/opencode/opencode.json"), &opencode).unwrap();
    let data = core.layout.home().to_path_buf();
    fs::create_dir_all(&data).unwrap();
    let entries = core.layout.ssh_entries();
    fs::write(
        &entries,
        format!("Host anclav-a\n  ProxyCommand {MOUNT_CLI} proxy /r --profile a\n"),
    )
    .unwrap();
    let wrapper = data.join(native_host::WRAPPER_FILE);
    fs::write(&wrapper, format!("#!/bin/sh\nexec '{MOUNT_CLI}' native-host\n")).unwrap();

    refresh(&core, Some(&home));

    let claude = read(&home.join(".claude.json"));
    assert_eq!(claude["mcpServers"], json!({}));
    assert_eq!(claude["z"], 1);
    assert_eq!(
        fs::read_to_string(home.join(".cursor/mcp.json")).unwrap(),
        cursor,
        "untouched"
    );
    assert_eq!(
        fs::read_to_string(home.join(".config/opencode/opencode.json")).unwrap(),
        opencode
    );
    assert_eq!(*core.integrations_by_hand.lock().unwrap(), ["OpenCode"]);
    assert!(!entries.exists());
    assert!(!wrapper.exists());
    assert!(core.integrations_off.load(Ordering::Acquire));
}

#[test]
fn commands_found_on_path_stay_in_either_kind_of_run() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    fs::create_dir_all(home.join(".cursor")).unwrap();
    fs::create_dir_all(home.join(".config/opencode")).unwrap();
    let cursor = r#"{"mcpServers":{"anclav":{"command":"anclav","args":["mcp"]}}}"#;
    let opencode = r#"{"mcp":{"anclav":{"type":"local","command":["npx","x"]}}}"#;
    fs::write(home.join(".cursor/mcp.json"), cursor).unwrap();
    fs::write(home.join(".config/opencode/opencode.json"), opencode).unwrap();
    let cli = dir.path().join("cli");
    fs::write(&cli, "").unwrap();
    let lasting = core(dir.path(), cli);
    let mut temporary = core(dir.path(), PathBuf::from(MOUNT_CLI));
    temporary.temporary = Some(TemporaryPlace::AppImage(TemporaryCause::SharedFolder));

    for run in [&lasting, &temporary] {
        refresh(run, Some(&home));
        assert_eq!(fs::read_to_string(home.join(".cursor/mcp.json")).unwrap(), cursor);
        assert_eq!(
            fs::read_to_string(home.join(".config/opencode/opencode.json")).unwrap(),
            opencode
        );
        assert!(!run.integrations_off.load(Ordering::Acquire));
        assert!(run.integrations_by_hand.lock().unwrap().is_empty());
    }
}

#[test]
fn a_lasting_run_repoints_dead_paths_and_leaves_the_person_s_choices_byte_for_byte() {
    let dir = tempfile::tempdir().unwrap();
    let cli = dir.path().join("cli");
    fs::write(&cli, "").unwrap();
    let core = core(dir.path(), cli.clone());
    let home = dir.path().join("home");
    fs::create_dir_all(home.join(".config/opencode")).unwrap();
    let claude = "{\n  \"zeta\": true,\n  \"mcpServers\": {\n    \"anclav\": {\n      \"command\": \"/gone/anclav\",\n      \"args\": [\"mcp\"],\n      \"env\": {\"K\": \"v\"}\n    }\n  },\n  \"alpha\": [1]\n}\n";
    fs::write(home.join(".claude.json"), claude).unwrap();
    let opencode =
        r#"{"mcp":{"anclav":{"type":"local","command":["/usr/bin/env","K=v","/gone/anclav","mcp"]}}}"#;
    fs::write(home.join(".config/opencode/opencode.json"), opencode).unwrap();

    refresh(&core, Some(&home));

    let text = fs::read_to_string(home.join(".claude.json")).unwrap();
    let root = read(&home.join(".claude.json"));
    assert_eq!(root["mcpServers"]["anclav"]["command"], json!(cli));
    assert_eq!(root["mcpServers"]["anclav"]["env"]["K"], "v");
    assert!(
        text.find("zeta").unwrap() < text.find("alpha").unwrap(),
        "order kept: {text}"
    );
    assert_eq!(
        fs::read_to_string(home.join(".config/opencode/opencode.json")).unwrap(),
        opencode,
        "an env command list is the person's: untouched"
    );
    assert!(!core.integrations_off.load(Ordering::Acquire));

    // Nothing stale any more: the next start writes nothing.
    let before = fs::metadata(home.join(".claude.json"))
        .unwrap()
        .modified()
        .unwrap();
    refresh(&core, Some(&home));
    assert_eq!(fs::read_to_string(home.join(".claude.json")).unwrap(), text);
    assert_eq!(
        fs::metadata(home.join(".claude.json"))
            .unwrap()
            .modified()
            .unwrap(),
        before
    );
}

#[test]
fn the_extension_copy_is_brought_up_to_date_only_when_one_was_made() {
    let dir = tempfile::tempdir().unwrap();
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../extensions/session-transfer");
    let (never, made) = (dir.path().join("never"), dir.path().join("made"));
    fs::create_dir_all(&never).unwrap();
    refresh_extension_copy(&never, Some(&shipped));
    assert!(!never.join(native_host::EXTENSION_COPY_DIR).exists());

    let copy = made.join(native_host::EXTENSION_COPY_DIR);
    fs::create_dir_all(&copy).unwrap();
    fs::write(copy.join("manifest.json"), r#"{"version":"0.0.1"}"#).unwrap();
    refresh_extension_copy(&made, None);
    assert_eq!(
        native_host::extension_copy_version(&made).as_deref(),
        Some("0.0.1"),
        "no extension in this build"
    );
    refresh_extension_copy(&made, Some(&shipped));
    let version = native_host::extension_copy_version(&made).unwrap();
    assert_ne!(version, "0.0.1", "this build's extension, in the same folder");
    assert!(copy.join("firefox/manifest.json").is_file());
}
