//! Unit tests for `DirectHost` RAM-only session secret delivery (`session.sock` +
//! `direct-exec`), conditional `env-<id>.sh` exports, harness wrapper auto-upgrade,
//! and custom endpoint merging into `~/.config/opencode/opencode.json`.

use std::ffi::OsStr;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use anclav_domain::{
    DIRECT_HARNESS_DIR, Endpoint, EndpointKind, EndpointName, EndpointUrl, EnvVar, ModelId, SecretValue,
    SecretVar,
};
use anclav_vmm_protocol::{ControlRequest, ControlResponse};
use serde_json::Value;

use crate::direct_browser::DirectBrowser;
use crate::direct_browser_sleep::BrowserSleepTracker;
use crate::direct_daemon::{ControlCtx, DirectConfig, dispatch_control};
use crate::direct_endpoints::sync_direct_endpoints;
use crate::direct_env::write_env_file;
use crate::direct_files::DirectFiles;
use crate::direct_harness::{ensure_harness_wrappers_in, remove_harness_symlinks_in};
use crate::direct_session::{
    DIRECT_PROXY_TOKEN_VAR, DIRECT_SESSION_SOCK_VAR, DirectSecrets, PROXY_ANTHROPIC_VAR, PROXY_OPENAI_VAR,
    ask_socket, augmented_path, is_managed_proxy_env, parse_direct_exec_args, spawn_session_socket,
};

fn secret(name: &str, value: &str) -> SecretVar {
    SecretVar {
        name: name.to_owned(),
        value: SecretValue::try_from(value.to_owned()).unwrap(),
    }
}

#[test]
fn env_file_omits_unconfigured_providers_and_never_writes_real_secrets() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let run_dir = dir.path().join("run");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&run_dir).unwrap();
    let cfg = DirectConfig {
        profile_id: "p1".into(),
        proxy_token: "aaaa1111".into(),
        ..DirectConfig::default()
    };

    write_env_file(&home, &run_dir, "p1", &cfg, 18080, false, false).unwrap();
    let none = fs::read_to_string(home.join(".config/env-bridge/env-p1.sh")).unwrap();
    assert!(
        none.contains(&format!("export {DIRECT_SESSION_SOCK_VAR}='")),
        "{none}"
    );
    assert!(!none.contains("ANTHROPIC_"), "{none}");
    assert!(
        !none.contains("OPENAI_") && !none.contains("CODEX_API_KEY"),
        "{none}"
    );

    write_env_file(&home, &run_dir, "p1", &cfg, 18080, true, false).unwrap();
    let ant = fs::read_to_string(home.join(".config/env-bridge/env-p1.sh")).unwrap();
    assert!(ant.contains("ANTHROPIC_BASE_URL='http://127.0.0.1:18080/anthropic'"));
    assert!(ant.contains("ANTHROPIC_API_KEY='sk-local-aaaa1111'"));
    assert!(
        !ant.contains("OPENAI_") && !ant.contains("CODEX_API_KEY"),
        "{ant}"
    );

    write_env_file(&home, &run_dir, "p1", &cfg, 18080, false, true).unwrap();
    let oai = fs::read_to_string(home.join(".config/env-bridge/env-p1.sh")).unwrap();
    assert!(oai.contains("OPENAI_BASE_URL='http://127.0.0.1:18080/openai/v1'"));
    assert!(oai.contains("OPENAI_API_KEY='sk-local-aaaa1111'"));
    assert!(oai.contains("CODEX_API_KEY='sk-local-aaaa1111'"));
    assert!(!oai.contains("ANTHROPIC_"), "{oai}");

    let ctx = ControlCtx {
        stop: Arc::new(AtomicBool::new(false)),
        files: Arc::new(Mutex::new(DirectFiles::new(home.clone()))),
        browser: Arc::new(Mutex::new(DirectBrowser::new(home.clone(), run_dir.clone()))),
        browser_sleep: Arc::new(Mutex::new(BrowserSleepTracker::default())),
        cfg: Arc::new(Mutex::new(cfg)),
        secrets: Arc::default(),
        home: home.clone(),
        run_dir,
        id: "p1".into(),
        started: Instant::now(),
        proxy_port: 18080,
        processes: Arc::default(),
    };
    assert_eq!(
        dispatch_control(
            ControlRequest::SessionSecrets {
                secrets: vec![secret("NEARAI_API_KEY", "sk-near-secret-never-on-disk")],
            },
            &ctx
        ),
        ControlResponse::Ok
    );
    let after = fs::read_to_string(home.join(".config/env-bridge/env-p1.sh")).unwrap();
    assert!(!after.contains("NEARAI_API_KEY"), "{after}");
    assert!(!after.contains("sk-near-secret-never-on-disk"), "{after}");
    assert!(!after.contains("ANTHROPIC_"), "{after}");
    assert!(!after.contains("OPENAI_"), "{after}");
}

#[test]
fn session_socket_serves_ram_only_secrets_with_zero_disk_writes() {
    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let run_dir = dir.path().join("run");
    fs::create_dir_all(&run_dir).unwrap();

    let cfg = Arc::new(Mutex::new(DirectConfig {
        profile_id: "p1".into(),
        proxy_token: "cafe1234".into(),
        environment: vec![EnvVar::new("MY_ENV", "hello").unwrap()],
        ..DirectConfig::default()
    }));
    let secrets = Arc::new(Mutex::new(DirectSecrets::default()));
    {
        let mut s = secrets.lock().unwrap();
        let rot = s.update_from_control(vec![
            secret(DIRECT_PROXY_TOKEN_VAR, "beef5678"),
            secret(PROXY_ANTHROPIC_VAR, "1"),
            secret("NEARAI_API_KEY", "sk-near-ram-only"),
            secret("OPENROUTER_API_KEY", "sk-or-ram-only"),
        ]);
        assert_eq!(rot.as_deref(), Some("beef5678"));
        cfg.lock().unwrap().proxy_token = rot.unwrap();
    }
    let stop = Arc::new(AtomicBool::new(false));
    let sock = spawn_session_socket(
        &run_dir,
        Arc::clone(&cfg),
        Arc::clone(&secrets),
        19090,
        Arc::clone(&stop),
    )
    .unwrap();

    let mode = fs::metadata(&sock).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);

    let (connected, vars) = ask_socket(&sock);
    assert!(connected);
    assert!(vars.contains(&(
        "ANTHROPIC_BASE_URL".into(),
        "http://127.0.0.1:19090/anthropic".into()
    )));
    assert!(vars.contains(&("ANTHROPIC_API_KEY".into(), "sk-local-beef5678".into())));
    assert!(
        !vars
            .iter()
            .any(|(k, _)| k.starts_with("OPENAI_") || k == "CODEX_API_KEY")
    );
    assert!(!vars.iter().any(|(k, _)| k.starts_with("ANCLAV_")));
    assert!(vars.contains(&("MY_ENV".into(), "hello".into())));
    assert!(vars.contains(&("NEARAI_API_KEY".into(), "sk-near-ram-only".into())));
    assert!(vars.contains(&("OPENROUTER_API_KEY".into(), "sk-or-ram-only".into())));

    // Enabling OpenAI proxy emits both OPENAI_API_KEY and CODEX_API_KEY proxy tokens.
    secrets
        .lock()
        .unwrap()
        .update_from_control(vec![secret(PROXY_OPENAI_VAR, "1")]);
    let (ok2, vars2) = ask_socket(&sock);
    assert!(ok2);
    assert!(vars2.contains(&(
        "OPENAI_BASE_URL".into(),
        "http://127.0.0.1:19090/openai/v1".into()
    )));
    assert!(vars2.contains(&("OPENAI_API_KEY".into(), "sk-local-beef5678".into())));
    assert!(vars2.contains(&("CODEX_API_KEY".into(), "sk-local-beef5678".into())));

    // Verify parse_direct_exec_args and PATH augmentation.
    let argv: Vec<String> = ["--socket", "/tmp/s.sock", "--", "/usr/bin/env", "-0"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    let (parsed_sock, bin, bin_args) = parse_direct_exec_args(&argv).unwrap();
    assert_eq!(parsed_sock.as_deref(), Some(Path::new("/tmp/s.sock")));
    assert_eq!(bin, "/usr/bin/env");
    assert_eq!(bin_args, &["-0".to_owned()]);

    let home = dir.path().join("home");
    let host_tools = home.join(crate::direct_tools::HOST_TOOLS_BIN_REL);
    // Appended even before host-tools/bin exists so live-enabled tools resolve without restarting SSH/OpenCode.
    assert!(!host_tools.exists());
    let aug = augmented_path(Some(&home), Some(OsStr::new("/usr/bin:/bin"))).unwrap();
    let parts: Vec<PathBuf> = std::env::split_paths(&aug).collect();
    assert_eq!(parts[0], home.join(".local/bin"));
    assert_eq!(parts.last(), Some(&host_tools));

    stop.store(true, Ordering::Relaxed);
}

#[test]
fn ensure_harness_wrappers_upgrades_raw_symlink_and_cleans_up() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let run_dir = dir.path().join("run");
    let sys_bin = dir.path().join("sys-bin");
    let local_bin = home.join(".local/bin");
    let pkg_dir = home.join(DIRECT_HARNESS_DIR).join("opencode");
    let ver_dir = pkg_dir.join("2.2.4");
    fs::create_dir_all(&ver_dir).unwrap();
    fs::create_dir_all(&local_bin).unwrap();
    fs::create_dir_all(&sys_bin).unwrap();
    fs::create_dir_all(&run_dir).unwrap();

    let raw_bin = ver_dir.join("opencode");
    fs::write(&raw_bin, "#!/bin/sh\necho \"raw:$1\"\n").unwrap();
    fs::set_permissions(&raw_bin, fs::Permissions::from_mode(0o755)).unwrap();
    std::os::unix::fs::symlink(&raw_bin, local_bin.join("opencode")).unwrap();
    std::os::unix::fs::symlink(&raw_bin, sys_bin.join("opencode")).unwrap();

    // Fake anclav-remote binary that echoes the received direct-exec invocation.
    let fake_exe = dir.path().join("anclav-remote-v1");
    fs::write(&fake_exe, "#!/bin/sh\nprintf '%s\\n' \"$*\"\n").unwrap();
    fs::set_permissions(&fake_exe, fs::Permissions::from_mode(0o755)).unwrap();

    ensure_harness_wrappers_in(&home, &run_dir, &sys_bin, &fake_exe);

    let expected_wrap = ver_dir.join(".anclav-wrap-opencode");
    assert_eq!(fs::read_link(local_bin.join("opencode")).unwrap(), expected_wrap);
    assert_eq!(fs::read_link(sys_bin.join("opencode")).unwrap(), expected_wrap);
    let script = fs::read_to_string(&expected_wrap).unwrap();
    assert!(script.contains("direct-exec --socket"), "{script}");

    let out = Command::new(local_bin.join("opencode"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("direct-exec --socket"), "{stdout}");
    assert!(stdout.contains("--version"), "{stdout}");

    // Upgrading anclav-remote refreshes the wrapper in place on next startup.
    let fake_exe_v2 = dir.path().join("anclav-remote-v2");
    fs::write(&fake_exe_v2, "#!/bin/sh\necho v2\n").unwrap();
    fs::set_permissions(&fake_exe_v2, fs::Permissions::from_mode(0o755)).unwrap();
    ensure_harness_wrappers_in(&home, &run_dir, &sys_bin, &fake_exe_v2);
    assert!(
        fs::read_to_string(&expected_wrap)
            .unwrap()
            .contains("anclav-remote-v2")
    );

    // Existing uninstall cleanup still removes upgraded wrapper symlinks.
    remove_harness_symlinks_in(&local_bin, &pkg_dir);
    remove_harness_symlinks_in(&sys_bin, &pkg_dir);
    assert!(fs::symlink_metadata(local_bin.join("opencode")).is_err());
    assert!(fs::symlink_metadata(sys_bin.join("opencode")).is_err());
}

#[test]
fn sync_direct_endpoints_merges_opencode_providers_without_clobbering_mcp() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let oc_path = home.join(".config/opencode/opencode.json");
    let codex_path = home.join(".codex/config.toml");
    let kimi_path = home.join(".kimi-code/config.toml");
    fs::create_dir_all(oc_path.parent().unwrap()).unwrap();
    fs::create_dir_all(codex_path.parent().unwrap()).unwrap();
    fs::create_dir_all(kimi_path.parent().unwrap()).unwrap();
    fs::write(
        &oc_path,
        r#"{
  "$schema": "https://opencode.ai/config.json",
  "mcp": { "computer-tools": { "type": "local", "command": ["/bin/mcp"], "enabled": true } },
  "providers": { "user-custom": { "name": "user-custom" } }
}"#,
    )
    .unwrap();
    fs::write(
        &codex_path,
        "model = \"o3\"\n\n[mcp_servers.computer-tools]\ncommand = \"/bin/mcp\"\n\n[model_providers.user-codex]\nname = \"user-codex\"\n",
    )
    .unwrap();
    fs::write(
        &kimi_path,
        "[mcp_servers.computer-tools]\ncommand = \"/bin/mcp\"\n\n[providers.user-kimi]\ntype = \"openai_legacy\"\n",
    )
    .unwrap();

    let mut ep = Endpoint::new(
        EndpointName::try_from("near".to_owned()).unwrap(),
        EndpointKind::OpenAi,
        EndpointUrl::try_from("https://cloud-api.near.ai/v1".to_owned()).unwrap(),
        vec![],
    )
    .unwrap();
    ep.models = vec![ModelId::try_from("deepseek-ai/DeepSeek-V3.1".to_owned()).unwrap()];

    sync_direct_endpoints(&home, &[ep]).unwrap();
    assert!(home.join(".config/env-bridge/direct-endpoints.json").exists());
    assert!(!home.join(".config/anclav/direct-endpoints.json").exists());
    let merged: Value = serde_json::from_slice(&fs::read(&oc_path).unwrap()).unwrap();
    assert_eq!(merged["mcp"]["computer-tools"]["enabled"], Value::Bool(true));
    assert!(merged["providers"].get("user-custom").is_some());
    assert_eq!(merged["providers"]["near"]["env"][0], "NEAR_API_KEY");
    assert_eq!(
        merged["providers"]["near"]["settings"]["baseURL"],
        "https://cloud-api.near.ai/v1"
    );
    assert!(
        merged["providers"]["near"]["models"]
            .get("deepseek-ai/DeepSeek-V3.1")
            .is_some()
    );
    let codex_merged = fs::read_to_string(&codex_path).unwrap();
    assert!(codex_merged.contains("model = \"o3\""), "{codex_merged}");
    assert!(
        codex_merged.contains("[mcp_servers.computer-tools]"),
        "{codex_merged}"
    );
    assert!(
        codex_merged.contains("[model_providers.user-codex]"),
        "{codex_merged}"
    );
    assert!(codex_merged.contains("[model_providers.near]"), "{codex_merged}");
    assert!(
        codex_merged.contains("base_url = \"https://cloud-api.near.ai/v1\""),
        "{codex_merged}"
    );
    let kimi_merged = fs::read_to_string(&kimi_path).unwrap();
    assert!(
        kimi_merged.contains("[mcp_servers.computer-tools]"),
        "{kimi_merged}"
    );
    assert!(kimi_merged.contains("[providers.user-kimi]"), "{kimi_merged}");
    assert!(kimi_merged.contains("[providers.near]"), "{kimi_merged}");
    assert!(
        kimi_merged.contains("api_key_env = \"NEAR_API_KEY\""),
        "{kimi_merged}"
    );

    // Clearing endpoints prunes ONLY anclav-managed "near", preserving MCP and user entries.
    sync_direct_endpoints(&home, &[]).unwrap();
    let pruned: Value = serde_json::from_slice(&fs::read(&oc_path).unwrap()).unwrap();
    assert_eq!(pruned["mcp"]["computer-tools"]["enabled"], Value::Bool(true));
    assert!(pruned["providers"].get("user-custom").is_some());
    assert!(pruned["providers"].get("near").is_none());
    let codex_pruned = fs::read_to_string(&codex_path).unwrap();
    assert!(
        codex_pruned.contains("[mcp_servers.computer-tools]")
            && codex_pruned.contains("[model_providers.user-codex]")
    );
    assert!(!codex_pruned.contains("[model_providers.near]"), "{codex_pruned}");
    let kimi_pruned = fs::read_to_string(&kimi_path).unwrap();
    assert!(
        kimi_pruned.contains("[mcp_servers.computer-tools]") && kimi_pruned.contains("[providers.user-kimi]")
    );
    assert!(!kimi_pruned.contains("[providers.near]"), "{kimi_pruned}");
    assert!(!home.join(".config/env-bridge/direct-endpoints.json").exists());
    assert!(!home.join(".config/anclav/direct-endpoints.json").exists());
}

#[test]
fn managed_proxy_env_detection_preserves_user_sk_local_values() {
    let hex_token = format!("sk-local-{}", "0123456789abcdef".repeat(2));
    assert!(is_managed_proxy_env(&hex_token, None));
    assert!(is_managed_proxy_env(
        "sk-local-short",
        Some("http://127.0.0.1:18080/anthropic")
    ));
    assert!(is_managed_proxy_env(
        "sk-local-short",
        Some("http://127.0.0.1:18080/openai/v1")
    ));
    assert!(is_managed_proxy_env("anclav-proxy-anything", None));

    assert!(!is_managed_proxy_env("sk-local-ollama", None));
    assert!(!is_managed_proxy_env(
        "sk-local-ollama",
        Some("http://127.0.0.1:11434/v1")
    ));
    assert!(!is_managed_proxy_env(
        "sk-local-ABCDEF0123456789ABCDEF0123456789",
        None
    ));
    assert!(!is_managed_proxy_env(
        "sk-local-short",
        Some("http://127.0.0.1:0/anthropic")
    ));
    assert!(!is_managed_proxy_env(
        "sk-ant-real",
        Some("http://127.0.0.1:18080/anthropic")
    ));
}
