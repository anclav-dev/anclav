use std::fs;
use std::os::unix::fs::symlink;

use anclav_domain::EndpointKind;

use super::*;

#[test]
fn discovers_opencode_and_claude_configs_with_redacted_previews() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();

    fs::create_dir_all(home.join(".config/opencode")).unwrap();
    fs::write(
        home.join(".config/opencode/opencode.jsonc"),
        r#"{
          // Custom local & remote providers
          "provider": {
            "my-deepseek": {
              "name": "Deep\u202ESeek\u0007 Gateway",
              "options": {
                "baseURL": "https://user:pass@api.deepseek.com/v1/",
                "apiKey": "sk-opencode-secret-key-9999",
                "headers": { "X-Team": "core" }
              },
              "models": {
                "deepseek-chat": {},
                "deepseek-reasoner": {},
              },
            },
            "local-ollama": {
              "baseURL": "http://127.0.0.1:11434/v1",
              "options": { "apiKey": "{env:OLLAMA_KEY}" },
              "models": ["qwen3:32b"]
            }
          }
        }"#,
    )
    .unwrap();

    fs::create_dir_all(home.join(".claude")).unwrap();
    fs::write(
        home.join(".claude/settings.json"),
        r#"{
          "env": {
            "ANTHROPIC_BASE_URL": "https://gateway.example.com/anthropic",
            "ANTHROPIC_AUTH_TOKEN": "sk-ant-secret-token-8888",
            "ANTHROPIC_MODEL": "claude-sonnet-4-6",
            "ANTHROPIC_CUSTOM_HEADERS": "X-Org: acme, X-Env: staging",
            "CLAUDE_CODE_USE_BEDROCK": "1",
            "AWS_REGION": "us-east-1"
          }
        }"#,
    )
    .unwrap();

    let found = discover_host_provider_configs(home);
    assert_eq!(found.len(), 3);
    assert_no_secrets_leaked(
        &found,
        &[
            "sk-opencode-secret-key-9999",
            "sk-ant-secret-token-8888",
            "user:pass",
        ],
    );

    let oc = found
        .iter()
        .find(|i| i.preview.id == "opencode:my-deepseek")
        .unwrap();
    assert_eq!(oc.preview.harness, "opencode");
    assert_eq!(oc.preview.label, "DeepSeek Gateway");
    assert_eq!(
        oc.preview.base_url.as_deref(),
        Some("https://api.deepseek.com/v1")
    );
    assert_eq!(oc.preview.kind, Some(EndpointKind::OpenAi));
    assert!(oc.preview.has_api_key);
    assert_eq!(
        oc.api_key.as_ref().unwrap().expose(),
        "sk-opencode-secret-key-9999"
    );
    assert_eq!(oc.headers.len(), 1);
    assert_eq!(oc.preview.hints, vec!["Custom headers"]);

    let ol = found
        .iter()
        .find(|i| i.preview.id == "opencode:local-ollama")
        .unwrap();
    assert_eq!(ol.preview.kind, Some(EndpointKind::Local));
    assert!(!ol.preview.has_api_key);
    assert!(ol.api_key.is_none());

    let cl = found.iter().find(|i| i.preview.id == "claude:settings").unwrap();
    assert_eq!(cl.preview.harness, "claude-code");
    assert_eq!(cl.preview.kind, Some(EndpointKind::Anthropic));
    assert!(cl.preview.has_api_key);
    assert!(cl.preview.hints.contains(&"Bedrock".to_owned()));
    assert!(cl.preview.hints.contains(&"Custom headers".to_owned()));
    assert_eq!(cl.headers.len(), 2);
}

#[test]
fn discovers_codex_and_kimi_configs_with_redacted_previews() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();

    fs::create_dir_all(home.join(".codex")).unwrap();
    fs::write(
        home.join(".codex/config.toml"),
        r#"
model = "o4-mini"
model_provider = "litellm"

[model_providers.litellm]
name = "LiteLLM Proxy"
base_url = "https://llm.example.com/v1"
experimental_bearer_token = "sk-codex-secret-7777"
"#,
    )
    .unwrap();

    fs::create_dir_all(home.join(".kimi")).unwrap();
    fs::write(
        home.join(".kimi/config.toml"),
        r#"
[providers.moonshot-gw]
type = "openai_legacy"
base_url = "https://kimi-gw.example.com/v1"
api_key = "sk-kimi-secret-6666"
model = "kimi-k2"
"#,
    )
    .unwrap();

    let found = discover_host_provider_configs(home);
    assert_eq!(found.len(), 2);
    assert_no_secrets_leaked(&found, &["sk-codex-secret-7777", "sk-kimi-secret-6666"]);

    let cx = found.iter().find(|i| i.preview.id == "codex:litellm").unwrap();
    assert_eq!(cx.preview.harness, "codex");
    assert_eq!(cx.preview.label, "LiteLLM Proxy");
    assert_eq!(cx.preview.models, vec!["o4-mini"]);
    assert!(cx.preview.has_api_key);

    let km = found.iter().find(|i| i.preview.id == "kimi:moonshot-gw").unwrap();
    assert_eq!(km.preview.harness, "kimi");
    assert_eq!(
        km.preview.base_url.as_deref(),
        Some("https://kimi-gw.example.com/v1")
    );
    assert_eq!(km.preview.models, vec!["kimi-k2"]);
    assert!(km.preview.has_api_key);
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
fn refuses_symlinks_and_oversized_config_files() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    fs::create_dir_all(home.join(".claude")).unwrap();
    fs::create_dir_all(home.join(".codex")).unwrap();

    let target = home.join("real.json");
    fs::write(
        &target,
        r#"{"env":{"ANTHROPIC_BASE_URL":"https://api.example.com/anthropic"}}"#,
    )
    .unwrap();
    symlink(&target, home.join(".claude/settings.json")).unwrap();

    let huge = format!(
        "[model_providers.big]\nbase_url = \"https://big.example.com/v1\"\n# {}\n",
        "x".repeat(MAX_HOST_CONFIG_BYTES + 128)
    );
    fs::write(home.join(".codex/config.toml"), huge).unwrap();

    assert!(discover_host_provider_configs(home).is_empty());
}

#[test]
fn strips_query_secrets_extracts_header_tokens_and_rejects_bad_urls_or_keys() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    fs::create_dir_all(home.join(".config/opencode")).unwrap();
    fs::write(
        home.join(".config/opencode/opencode.json"),
        r#"{
          "provider": {
            "gemini-gw": {
              "options": {
                "baseURL": "https://gw.example.com/v1beta?key=AIzaSySECRET9999&a=x@y#frag",
                "headers": {
                  "Authorization": "Bearer sk-extracted-from-header-1234",
                  "Host": "evil.example",
                  "Transfer-Encoding": "chunked",
                  "X-Tenant": "team-1"
                }
              }
            },
            "short-key": {
              "baseURL": "https://api.example.com/v1",
              "apiKey": "tiny"
            },
            "bad-url": {
              "baseURL": "https://not a valid url"
            }
          }
        }"#,
    )
    .unwrap();

    let found = discover_host_provider_configs(home);
    // `bad-url` is dropped; `gemini-gw` and `short-key` remain.
    assert_eq!(found.len(), 2);
    assert_no_secrets_leaked(&found, &["AIzaSySECRET9999", "sk-extracted-from-header-1234"]);

    let gw = found
        .iter()
        .find(|i| i.preview.id == "opencode:gemini-gw")
        .unwrap();
    assert_eq!(
        gw.preview.base_url.as_deref(),
        Some("https://gw.example.com/v1beta")
    );
    assert!(gw.preview.has_api_key);
    assert_eq!(
        gw.api_key.as_ref().unwrap().expose(),
        "sk-extracted-from-header-1234"
    );
    // Only safe non-credential, non-framing header survives into plaintext headers.
    assert_eq!(gw.headers.len(), 1);
    assert_eq!(gw.headers[0].name, "X-Tenant");

    // Invalid/too-short key yields has_api_key == false.
    let sk = found
        .iter()
        .find(|i| i.preview.id == "opencode:short-key")
        .unwrap();
    assert!(!sk.preview.has_api_key);
    assert!(sk.api_key.is_none());
}

fn write_fixture(path: &Path, body: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, body).unwrap();
}

#[test]
fn discovers_opencode_api_alias_key_only_claude_plain_key_codex_auth_and_env_overrides() {
    use anclav_app::HostConfigDestination;
    use anclav_domain::Provider;

    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();

    // Custom OPENCODE_CONFIG using `api` alias and key-only entries (no baseURL).
    let custom_cfg = home.join("custom-opencode.json");
    write_fixture(
        &custom_cfg,
        r#"{
          "provider": {
            "my-alias": {
              "api": "https://alias.example.com/v1",
              "options": { "apiKey": "sk-alias-secret-1111" }
            },
            "anthropic": { "options": { "apiKey": "sk-ant-keyonly-2222" } },
            "nearai": { "name": "NEAR AI Cloud", "options": { "apiKey": "sk-near-keyonly-3333" } }
          }
        }"#,
    );

    // XDG_CONFIG_HOME + OPENCODE_CONFIG_DIR + XDG_DATA_HOME overrides.
    let xdg_cfg = home.join("xdg-cfg");
    write_fixture(
        &xdg_cfg.join("opencode/opencode.json"),
        r#"{"provider":{"xdg-gw":{"options":{"api":"https://xdg.example.com/v1"}}}}"#,
    );
    let oc_dir = home.join("oc-dir");
    write_fixture(
        &oc_dir.join("config.json"),
        r#"{"provider":{"dir-gw":{"options":{"baseURL":"https://dir.example.com/v1"}}}}"#,
    );
    let xdg_data = home.join("xdg-data");
    write_fixture(
        &xdg_data.join("opencode/auth.json"),
        r#"{"deepseek":{"type":"api","key":"sk-xdg-data-4444"}}"#,
    );

    // Plain Claude ANTHROPIC_API_KEY and Codex ~/.codex/auth.json literal OPENAI_API_KEY.
    write_fixture(
        &home.join(".claude/settings.json"),
        r#"{"env":{"ANTHROPIC_API_KEY":"sk-ant-plain-5555"}}"#,
    );
    write_fixture(
        &home.join(".codex/auth.json"),
        r#"{"OPENAI_API_KEY":"sk-openai-codex-6666"}"#,
    );

    let env = HostDiscoverEnv {
        opencode_config: Some(custom_cfg),
        opencode_config_dir: Some(oc_dir),
        xdg_config_home: Some(xdg_cfg),
        xdg_data_home: Some(xdg_data),
        ..HostDiscoverEnv::default()
    };
    let found = discover_host_provider_configs_with_env(home, &env);
    assert_no_secrets_leaked(
        &found,
        &[
            "sk-alias-secret-1111",
            "sk-ant-keyonly-2222",
            "sk-near-keyonly-3333",
            "sk-xdg-data-4444",
            "sk-ant-plain-5555",
            "sk-openai-codex-6666",
        ],
    );

    let alias = found
        .iter()
        .find(|i| i.preview.id == "opencode:my-alias")
        .unwrap();
    assert_eq!(
        alias.preview.base_url.as_deref(),
        Some("https://alias.example.com/v1")
    );
    assert_eq!(alias.preview.destination, HostConfigDestination::OwnModel);

    let ant = found
        .iter()
        .find(|i| i.preview.id == "opencode:anthropic")
        .unwrap();
    assert_eq!(ant.provider, Some(Provider::Anthropic));
    assert_eq!(ant.preview.destination, HostConfigDestination::ProviderKey);

    let near = found.iter().find(|i| i.preview.id == "opencode:nearai").unwrap();
    assert_eq!(near.preview.destination, HostConfigDestination::SecretVariable);
    assert_eq!(near.secret_vars[0].0.as_str(), "NEARAI_API_KEY");

    assert!(found.iter().any(|i| i.preview.id == "opencode:xdg-gw"));
    assert!(found.iter().any(|i| i.preview.id == "opencode:dir-gw"));
    assert!(found.iter().any(|i| i.preview.id == "opencode-cred:deepseek"));

    let claude = found.iter().find(|i| i.preview.id == "claude:anthropic").unwrap();
    assert_eq!(claude.provider, Some(Provider::Anthropic));
    assert_eq!(claude.preview.destination, HostConfigDestination::ProviderKey);

    let codex = found.iter().find(|i| i.preview.id == "codex:openai").unwrap();
    assert_eq!(codex.provider, Some(Provider::OpenAi));
    assert_eq!(codex.preview.destination, HostConfigDestination::ProviderKey);
}

#[test]
fn merges_opencode_own_model_with_cred_and_keeps_bedrock_token() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    write_fixture(
        &home.join(".config/opencode/opencode.json"),
        r#"{"provider":{"my-gw":{"options":{"baseURL":"https://gw.example.com/v1"}}}}"#,
    );
    write_fixture(
        &home.join(".local/share/opencode/auth.json"),
        r#"{"my-gw":{"type":"api","key":"sk-merged-key-123456"}}"#,
    );
    write_fixture(
        &home.join(".claude/settings.json"),
        r#"{"env":{"CLAUDE_CODE_USE_BEDROCK":"1","AWS_REGION":"us-east-1","ANTHROPIC_AUTH_TOKEN":"sk-bedrock-tok-9999"}}"#,
    );
    let found = discover_host_provider_configs(home);
    assert_eq!(found.len(), 2, "{found:?}");
    let gw = found.iter().find(|i| i.preview.id == "opencode:my-gw").unwrap();
    assert!(gw.preview.has_api_key);
    assert_eq!(gw.api_key.as_ref().unwrap().expose(), "sk-merged-key-123456");
    let cl = found.iter().find(|i| i.preview.id == "claude:settings").unwrap();
    assert!(
        cl.secret_vars
            .iter()
            .any(|(k, v)| k.as_str() == "ANTHROPIC_AUTH_TOKEN" && v.expose() == "sk-bedrock-tok-9999")
    );
}
