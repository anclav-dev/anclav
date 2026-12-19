use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

use anclav_app::HostConfigDestination;
use anclav_domain::{EndpointKind, Provider};

use super::*;

fn write_fixture(path: &Path, body: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, body).unwrap();
}

fn assert_no_secrets_leaked(found: &[ResolvedHostConfig], secrets: &[&str]) {
    for item in found {
        let preview_dbg = format!("{:?}", item.preview);
        let resolved_dbg = format!("{item:?}");
        for secret in secrets {
            assert!(!preview_dbg.contains(secret), "leaked {secret} in preview");
            assert!(!resolved_dbg.contains(secret), "leaked {secret} in Debug");
        }
    }
}

#[test]
fn opencode_applies_default_model_and_small_model_hints_when_provider_has_no_explicit_models() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    write_fixture(
        &home.join(".config/opencode/opencode.jsonc"),
        r#"{
          // Top-level default models
          "model": "my-gw/deepseek-r1",
          "small_model": "my-gw/deepseek-chat",
          "provider": {
            "my-gw": {
              "options": {
                "baseURL": "https://gw.example.com/v1",
                "apiKey": "sk-oc-default-model-1111"
              }
            },
            "explicit-gw": {
              "options": { "baseURL": "https://explicit.example.com/v1" },
              "models": ["custom-only-model"]
            }
          }
        }"#,
    );

    let found = discover_host_provider_configs(home);
    assert_no_secrets_leaked(&found, &["sk-oc-default-model-1111"]);

    let gw = found.iter().find(|i| i.preview.id == "opencode:my-gw").unwrap();
    assert_eq!(gw.preview.harness, "opencode");
    assert_eq!(gw.preview.models, vec!["deepseek-r1", "deepseek-chat"]);

    let exp = found
        .iter()
        .find(|i| i.preview.id == "opencode:explicit-gw")
        .unwrap();
    assert_eq!(exp.preview.models, vec!["custom-only-model"]);
}

#[test]
fn claude_discovers_primary_api_key_from_claude_json_and_dedups_against_settings() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    write_fixture(
        &home.join(".claude.json"),
        r#"{
          "primaryApiKey": "sk-ant-primary-json-1111",
          "oauthAccount": { "accessToken": "oauth-must-ignore-9999" }
        }"#,
    );

    let found = discover_host_provider_configs(home);
    assert_eq!(found.len(), 1);
    assert_no_secrets_leaked(&found, &["sk-ant-primary-json-1111", "oauth-must-ignore-9999"]);
    let ant = &found[0];
    assert_eq!(ant.preview.id, "claude:anthropic");
    assert_eq!(ant.preview.harness, "claude-code");
    assert_eq!(ant.preview.source, "~/.claude.json");
    assert_eq!(ant.preview.destination, HostConfigDestination::ProviderKey);
    assert_eq!(ant.provider, Some(Provider::Anthropic));
    assert_eq!(ant.api_key.as_ref().unwrap().expose(), "sk-ant-primary-json-1111");

    // When CLAUDE_CONFIG_DIR/settings.json also provides ANTHROPIC_API_KEY,
    // settings.json wins and ~/.claude.json does not create a duplicate.
    let claude_dir = home.join("custom-claude");
    write_fixture(
        &claude_dir.join("settings.json"),
        r#"{"env":{"ANTHROPIC_API_KEY":"sk-ant-settings-wins-2222"}}"#,
    );
    let env = HostDiscoverEnv {
        claude_config_dir: Some(claude_dir),
        ..HostDiscoverEnv::default()
    };
    let deduped = discover_host_provider_configs_with_env(home, &env);
    assert_eq!(deduped.len(), 1);
    assert_eq!(deduped[0].preview.source, "claude");
    assert_eq!(
        deduped[0].api_key.as_ref().unwrap().expose(),
        "sk-ant-settings-wins-2222"
    );
}

#[test]
fn codex_home_promotes_http_headers_auth_keeps_env_key_hint_and_reads_bedrock_key() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let codex_home = home.join("custom-codex");
    write_fixture(
        &codex_home.join("config.toml"),
        r#"
model = "gpt-5.2"
model_provider = "corp"

[model_providers.corp]
name = "Corp Gateway"
base_url = "https://corp.example.com/v1"
env_key = "CORP_GW_API_KEY"
http_headers = { "Authorization" = "Bearer sk-codex-hdr-secret-3333", "X-Team" = "infra", "Host" = "evil.example" }
"#,
    );
    write_fixture(
        &codex_home.join("auth.json"),
        r#"{
          "OPENAI_API_KEY": "sk-codex-openai-4444",
          "bedrock_api_key": "bedrock-example-value"
        }"#,
    );

    let env = HostDiscoverEnv {
        codex_home: Some(codex_home),
        ..HostDiscoverEnv::default()
    };
    let found = discover_host_provider_configs_with_env(home, &env);
    assert_eq!(found.len(), 3);
    assert_no_secrets_leaked(
        &found,
        &[
            "sk-codex-hdr-secret-3333",
            "sk-codex-openai-4444",
            "bedrock-example-value",
        ],
    );

    let corp = found.iter().find(|i| i.preview.id == "codex:corp").unwrap();
    assert_eq!(corp.preview.harness, "codex");
    assert!(corp.preview.has_api_key);
    assert_eq!(
        corp.api_key.as_ref().unwrap().expose(),
        "sk-codex-hdr-secret-3333"
    );
    assert_eq!(corp.headers.len(), 1);
    assert_eq!(corp.headers[0].name, "X-Team");
    assert_eq!(corp.headers[0].value, "infra");
    assert!(corp.preview.hints.contains(&"Custom headers".to_owned()));
    assert!(corp.preview.hints.contains(&"CORP_GW_API_KEY".to_owned()));

    let bedrock = found.iter().find(|i| i.preview.id == "codex:bedrock").unwrap();
    assert_eq!(bedrock.preview.harness, "codex");
    assert_eq!(bedrock.preview.destination, HostConfigDestination::SecretVariable);
    assert_eq!(bedrock.secret_vars[0].0.as_str(), "AWS_BEARER_TOKEN_BEDROCK");
    assert_eq!(bedrock.secret_vars[0].1.expose(), "bedrock-example-value");
}

#[test]
fn kimi_code_home_promotes_custom_headers_auth_and_keeps_api_key_env_hint() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let kimi_home = home.join("custom-kimi");
    write_fixture(
        &kimi_home.join("config.toml"),
        r#"
[providers.moon-gw]
type = "openai"
base_url = "https://moon.example.com/v1"
api_key_env = "MOON_CUSTOM_KEY"
model = "kimi-k2.5"

[providers.moon-gw.custom_headers]
x-api-key = "sk-kimi-hdr-secret-6666"
X-Client = "anclav-test"
Transfer-Encoding = "chunked"
"#,
    );

    let env = HostDiscoverEnv {
        kimi_code_home: Some(kimi_home),
        ..HostDiscoverEnv::default()
    };
    let found = discover_host_provider_configs_with_env(home, &env);
    assert_eq!(found.len(), 1);
    assert_no_secrets_leaked(&found, &["sk-kimi-hdr-secret-6666"]);

    let km = &found[0];
    assert_eq!(km.preview.id, "kimi:moon-gw");
    assert_eq!(km.preview.harness, "kimi");
    assert!(km.preview.has_api_key);
    assert_eq!(km.api_key.as_ref().unwrap().expose(), "sk-kimi-hdr-secret-6666");
    assert_eq!(km.headers.len(), 1);
    assert_eq!(km.headers[0].name, "X-Client");
    assert!(km.preview.hints.contains(&"Custom headers".to_owned()));
    assert!(km.preview.hints.contains(&"MOON_CUSTOM_KEY".to_owned()));
}

#[test]
fn discovers_copilot_jsonc_cursor_cli_config_and_antigravity_settings() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let copilot_home = home.join("custom-copilot");
    let cursor_dir = home.join("custom-cursor");

    // Copilot JSONC config with comments and trailing comma.
    write_fixture(
        &copilot_home.join("config.json"),
        r#"{
          // Fine-grained Copilot token
          "github_token": "github_pat_copilot_secret_7777",
        }"#,
    );
    // OAuth copilot fallback should be skipped if it were the only config.
    write_fixture(
        &home.join(".copilot/config.json"),
        r#"{"type":"oauth","token":"gho_oauth_skip_8888"}"#,
    );

    // Cursor cli-config.json (never touches Cursor SQLite).
    write_fixture(
        &cursor_dir.join("cli-config.json"),
        r#"{
          // Cursor CLI settings
          "apiKey": "key_cursor_secret_8888",
          "openaiBaseUrl": "https://cursor-gw.example.com/v1?token=stripme",
          "openaiApiKey": "sk-cursor-oai-9999",
          "model": { "modelId": "claude-sonnet-4-6" },
        }"#,
    );

    // Antigravity CLI settings.json (and fake oauth_creds.json that must be ignored).
    write_fixture(
        &home.join(".gemini/antigravity-cli/settings.json"),
        r#"{
          "GEMINI_API_KEY": "AIzaSyGeminiSecret1010",
          "model": "gemini-2.5-pro"
        }"#,
    );
    write_fixture(
        &home.join(".gemini/oauth_creds.json"),
        r#"{"access_token":"ya29.oauth-must-never-be-read"}"#,
    );

    let env = HostDiscoverEnv {
        copilot_home: Some(copilot_home),
        cursor_config_dir: Some(cursor_dir),
        ..HostDiscoverEnv::default()
    };
    let found = discover_host_provider_configs_with_env(home, &env);
    assert_eq!(found.len(), 4);
    assert_no_secrets_leaked(
        &found,
        &[
            "github_pat_copilot_secret_7777",
            "gho_oauth_skip_8888",
            "key_cursor_secret_8888",
            "sk-cursor-oai-9999",
            "stripme",
            "AIzaSyGeminiSecret1010",
            "ya29.oauth-must-never-be-read",
        ],
    );

    let cp = found.iter().find(|i| i.preview.id == "copilot:github").unwrap();
    assert_eq!(cp.preview.harness, "copilot");
    assert_eq!(cp.preview.source, "~/.copilot/config.json");
    assert_eq!(cp.preview.destination, HostConfigDestination::ProviderKey);
    assert_eq!(cp.provider, Some(Provider::GitHub));
    assert_eq!(
        cp.api_key.as_ref().unwrap().expose(),
        "github_pat_copilot_secret_7777"
    );

    let cur_key = found.iter().find(|i| i.preview.id == "cursor:api-key").unwrap();
    assert_eq!(cur_key.preview.harness, "cursor");
    assert_eq!(cur_key.preview.source, "cli-config.json");
    assert_eq!(cur_key.preview.destination, HostConfigDestination::SecretVariable);
    assert_eq!(cur_key.secret_vars[0].0.as_str(), "CURSOR_API_KEY");
    assert_eq!(cur_key.secret_vars[0].1.expose(), "key_cursor_secret_8888");

    let cur_ep = found
        .iter()
        .find(|i| i.preview.id == "cursor:custom-endpoint")
        .unwrap();
    assert_eq!(cur_ep.preview.harness, "cursor");
    assert_eq!(cur_ep.preview.destination, HostConfigDestination::OwnModel);
    assert_eq!(cur_ep.preview.kind, Some(EndpointKind::OpenAi));
    assert_eq!(
        cur_ep.preview.base_url.as_deref(),
        Some("https://cursor-gw.example.com/v1")
    );
    assert_eq!(cur_ep.preview.models, vec!["claude-sonnet-4-6"]);
    assert_eq!(cur_ep.api_key.as_ref().unwrap().expose(), "sk-cursor-oai-9999");

    let ag = found
        .iter()
        .find(|i| i.preview.id == "antigravity:google")
        .unwrap();
    assert_eq!(ag.preview.harness, "antigravity");
    assert_eq!(ag.preview.source, "~/.gemini/antigravity-cli/settings.json");
    assert_eq!(ag.preview.destination, HostConfigDestination::ProviderKey);
    assert_eq!(ag.provider, Some(Provider::Google));
    assert_eq!(ag.preview.models, vec!["gemini-2.5-pro"]);
    assert_eq!(ag.api_key.as_ref().unwrap().expose(), "AIzaSyGeminiSecret1010");
}

#[test]
fn extra_harnesses_refuse_symlinks_and_skip_copilot_oauth() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();

    let target = home.join("real-copilot.json");
    write_fixture(&target, r#"{"github_token":"github_pat_symlink_1111"}"#);
    fs::create_dir_all(home.join(".copilot")).unwrap();
    symlink(&target, home.join(".copilot/config.json")).unwrap();

    write_fixture(
        &home.join(".config/copilot/config.json"),
        r#"{"auth_type":"oauth","token":"gho_oauth_only_2222"}"#,
    );

    assert!(discover_host_provider_configs(home).is_empty());
}
