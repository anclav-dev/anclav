use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

use anclav_domain::{EndpointKind, Provider};

use super::opencode_db::{is_safe_api_key_env_var, sqlite_readonly_uri};
use super::*;

fn run_sqlite_fixture(db_path: &Path, sql: &str) {
    rusqlite::Connection::open(db_path)
        .unwrap()
        .execute_batch(sql)
        .unwrap();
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
fn env_var_allowlist_rejects_dangerous_and_non_credential_names() {
    for blocked in [
        "OPENCODE_PERMISSION",
        "OPENCODE_API_KEY",
        "NODE_OPTIONS",
        "NODE_API_KEY",
        "HTTPS_PROXY",
        "HTTP_PROXY",
        "PROXY_KEY",
        "CLAUDE_API_KEY",
        "CODEX_API_KEY",
        "PYTHONSTARTUP",
        "GIT_SSH_COMMAND",
        "SSL_CERT_FILE",
        "LD_PRELOAD",
        "DYLD_INSERT_LIBRARIES",
        "AZURE_RESOURCE_NAME",
    ] {
        assert!(!is_safe_api_key_env_var(blocked), "must reject {blocked}");
    }
    for allowed in [
        "NEARAI_API_KEY",
        "AZURE_API_KEY",
        "HF_TOKEN",
        "REPLICATE_API_TOKEN",
        "ACME_ACCESS_TOKEN",
        "ACME_AUTH_TOKEN",
        "ACME_SECRET_KEY",
        "ACME_KEY",
    ] {
        assert!(is_safe_api_key_env_var(allowed), "must accept {allowed}");
    }
}

#[test]
fn sqlite_readonly_uri_encodes_special_chars_and_collapses_leading_slashes() {
    assert_eq!(
        sqlite_readonly_uri(Path::new("//tmp/a?b#c%20 d/opencode.db")).as_deref(),
        Some("file:/tmp/a%3Fb%23c%2520 d/opencode.db?mode=ro")
    );
}

#[test]
fn discovers_opencode_v2_sqlite_db_and_auth_json_with_redacted_previews() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let share = home.join(".local/share/opencode");
    fs::create_dir_all(&share).unwrap();

    let db_path = share.join("opencode.db");
    let catalog_body = serde_json::json!({
        "nearai": {
            "id": "nearai",
            "name": "NEAR AI Cloud",
            "env": ["NEARAI_API_KEY"],
            "api": "https://cloud-api.near.ai/v1",
            "models": {
                "deepseek-ai/DeepSeek-V4.1-Flash-1017-abliterated": {}
            }
        },
        "openai": {
            "id": "openai",
            "name": "OpenAI",
            "env": ["OPENAI_API_KEY"]
        },
        "acme-gw": {
            "id": "acme-gw",
            "name": "Acme Gateway",
            "api": "https://gw.acme.example/v1",
            "models": ["acme-large"]
        }
    });
    // Store `body` as a JSON string (OpenCode v2.2+ format).
    let kv_val = serde_json::json!({
        "updatedAt": 1_700_000_000,
        "digest": "abc",
        "body": catalog_body.to_string()
    })
    .to_string()
    .replace('\'', "''");

    let sql = format!(
        "PRAGMA journal_mode=WAL;
         CREATE TABLE credential(id TEXT PRIMARY KEY, integration_id TEXT, label TEXT, value TEXT, active INTEGER);
         CREATE TABLE kv(key TEXT PRIMARY KEY, value TEXT);
         INSERT INTO credential VALUES
           ('c1', 'nearai', 'NEAR AI Cloud', '{{\"type\":\"key\",\"key\":\"sk-near-secret-111111\"}}', 1),
           ('c2', 'openai', 'OpenAI Personal', '{{\"type\":\"key\",\"key\":\"sk-oai-secret-222222\"}}', 1),
           ('c3', 'acme-gw', 'Acme Gateway', '{{\"type\":\"key\",\"key\":\"sk-acme-secret-333333\"}}', 1),
           ('c4', 'anthropic', 'Inactive', '{{\"type\":\"key\",\"key\":\"sk-inactive-444444\"}}', 0),
           ('c5', 'github', 'OAuth', '{{\"type\":\"oauth\",\"key\":\"gho_oauth_skip_555555\"}}', 1);
         INSERT INTO kv VALUES ('models-dev:v4:catalog', '{kv_val}');"
    );
    run_sqlite_fixture(&db_path, &sql);

    fs::write(
        share.join("auth.json"),
        r#"{
          "nearai": { "type": "api", "key": "sk-near-old-000000" },
          "deepseek": { "type": "api", "key": "sk-ds-secret-666666" },
          "claude-oauth": { "type": "oauth", "key": "oauth-should-skip" }
        }"#,
    )
    .unwrap();

    let found = discover_host_provider_configs(home);
    assert_eq!(found.len(), 4);
    assert_no_secrets_leaked(
        &found,
        &[
            "sk-near-secret-111111",
            "sk-oai-secret-222222",
            "sk-acme-secret-333333",
            "sk-inactive-444444",
            "sk-ds-secret-666666",
            "sk-near-old-000000",
        ],
    );

    let by_id = |id: &str| found.iter().find(|i| i.preview.id == id).unwrap();
    let near = by_id("opencode-cred:nearai");
    assert_eq!(near.preview.harness, "opencode");
    assert_eq!(near.preview.label, "NEAR AI Cloud");
    assert_eq!(near.preview.source, "OpenCode (opencode.db)");
    assert!(near.preview.has_api_key);
    assert_eq!(near.preview.hints, vec!["NEARAI_API_KEY"]);
    assert_eq!(
        near.preview.models,
        vec!["deepseek-ai/DeepSeek-V4.1-Flash-1017-abliterated"]
    );
    assert_eq!(near.provider, None);
    assert_eq!(near.preview.kind, None);
    assert_eq!(near.secret_vars[0].0.as_str(), "NEARAI_API_KEY");
    assert_eq!(near.secret_vars[0].1.expose(), "sk-near-secret-111111");

    let oai = by_id("opencode-cred:openai");
    assert_eq!(oai.provider, Some(Provider::OpenAi));
    assert_eq!(oai.api_key.as_ref().unwrap().expose(), "sk-oai-secret-222222");

    let acme = by_id("opencode-cred:acme-gw");
    assert_eq!(acme.preview.kind, Some(EndpointKind::OpenAi));
    assert_eq!(
        acme.preview.base_url.as_deref(),
        Some("https://gw.acme.example/v1")
    );
    assert_eq!(acme.api_key.as_ref().unwrap().expose(), "sk-acme-secret-333333");

    let ds = by_id("opencode-cred:deepseek");
    assert_eq!(ds.preview.harness, "opencode");
    assert_eq!(ds.preview.source, "OpenCode (auth.json)");
    assert_eq!(ds.preview.hints, vec!["DEEPSEEK_API_KEY"]);
    assert_eq!(ds.secret_vars[0].1.expose(), "sk-ds-secret-666666");
}

#[test]
fn filters_catalog_env_vars_supports_object_body_and_special_uri_paths() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home ?# % dir");
    let share = home.join(".local/share/opencode");
    fs::create_dir_all(&share).unwrap();

    // Store `body` as an inline JSON object (non-stringified form).
    let kv_val = serde_json::json!({
        "updatedAt": 1_700_000_000,
        "body": {
            "nearai": {
                "name": "NEAR AI Cloud",
                "env": ["OPENCODE_PERMISSION", "NODE_OPTIONS"]
            },
            "azure": {
                "name": "Azure OpenAI",
                "env": ["AZURE_RESOURCE_NAME", "AZURE_API_KEY"]
            },
            "node": {
                "name": "Poisoned Runtime",
                "env": ["OPENCODE_PERMISSION", "NODE_OPTIONS", "HTTPS_PROXY"]
            }
        }
    })
    .to_string()
    .replace('\'', "''");

    let sql = format!(
        "CREATE TABLE credential(id TEXT PRIMARY KEY, integration_id TEXT, label TEXT, value TEXT, active INTEGER);
         CREATE TABLE kv(key TEXT PRIMARY KEY, value TEXT);
         INSERT INTO credential VALUES
           ('1', 'nearai', 'NEAR AI Cloud', '{{\"type\":\"key\",\"key\":\"sk-near-safe-111111\"}}', 1),
           ('2', 'azure', 'Azure OpenAI', '{{\"type\":\"key\",\"key\":\"sk-azure-safe-222222\"}}', 1),
           ('3', 'node', 'Poisoned Runtime', '{{\"type\":\"key\",\"key\":\"sk-poison-333333\"}}', 1);
         INSERT INTO kv VALUES ('models-dev:v4:catalog', '{kv_val}');"
    );
    run_sqlite_fixture(&share.join("opencode.db"), &sql);

    let found = discover_host_provider_configs(&home);
    assert_eq!(found.len(), 2, "poisoned `node` provider must be rejected");
    assert_no_secrets_leaked(
        &found,
        &["sk-near-safe-111111", "sk-azure-safe-222222", "sk-poison-333333"],
    );

    let near = found
        .iter()
        .find(|i| i.preview.id == "opencode-cred:nearai")
        .unwrap();
    assert_eq!(near.secret_vars[0].0.as_str(), "NEARAI_API_KEY");

    let azure = found
        .iter()
        .find(|i| i.preview.id == "opencode-cred:azure")
        .unwrap();
    assert_eq!(azure.secret_vars[0].0.as_str(), "AZURE_API_KEY");
}

#[test]
fn refuses_symlinked_opencode_db_and_auth_json() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let share = home.join(".local/share/opencode");
    fs::create_dir_all(&share).unwrap();

    let real_db = home.join("real.db");
    run_sqlite_fixture(
        &real_db,
        "CREATE TABLE credential(id TEXT, integration_id TEXT, label TEXT, value TEXT, active INTEGER);
         INSERT INTO credential VALUES ('1','nearai','NEAR','{\"type\":\"key\",\"key\":\"sk-sym-12345678\"}',1);",
    );
    symlink(&real_db, share.join("opencode.db")).unwrap();

    let real_auth = home.join("real-auth.json");
    let auth_body = r#"{"deepseek":{"type":"api","key":"sk-sym-auth-123456"}}"#;
    fs::write(&real_auth, auth_body).unwrap();
    symlink(&real_auth, share.join("auth.json")).unwrap();

    assert!(discover_host_provider_configs(home).is_empty());
}

#[test]
fn queries_latest_models_dev_catalog_version_dynamically() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let share = home.join(".local/share/opencode");
    fs::create_dir_all(&share).unwrap();

    let v4 = serde_json::json!({
        "body": { "nearai": { "name": "Old v4", "env": ["NEARAI_API_KEY"], "models": ["old-model"] } }
    })
    .to_string()
    .replace('\'', "''");
    let v5 = serde_json::json!({
        "body": { "nearai": { "name": "NEAR AI v5", "env": ["NEARAI_API_KEY"], "models": ["new-model"] } }
    })
    .to_string()
    .replace('\'', "''");
    let sql = format!(
        "CREATE TABLE credential(id TEXT PRIMARY KEY, integration_id TEXT, label TEXT, value TEXT, active INTEGER);
         CREATE TABLE kv(key TEXT PRIMARY KEY, value TEXT);
         INSERT INTO credential VALUES ('1', 'nearai', '', '{{\"type\":\"key\",\"key\":\"sk-near-v5-123456\"}}', 1);
         INSERT INTO kv VALUES ('models-dev:v4:catalog', '{v4}'), ('models-dev:v5:catalog', '{v5}');"
    );
    run_sqlite_fixture(&share.join("opencode.db"), &sql);

    let found = discover_host_provider_configs(home);
    let near = found
        .iter()
        .find(|i| i.preview.id == "opencode-cred:nearai")
        .unwrap();
    assert_eq!(near.preview.label, "NEAR AI v5");
    assert_eq!(near.preview.models, vec!["new-model"]);
}

#[test]
fn reads_keys_still_in_the_wal_and_never_writes_the_database() {
    let dir = tempfile::tempdir().unwrap();
    let share = dir.path().join(".local/share/opencode");
    fs::create_dir_all(&share).unwrap();
    let db_path = share.join("opencode.db");
    // OpenCode's own connection stays open, so the row lives only in `-wal`.
    let writer = rusqlite::Connection::open(&db_path).unwrap();
    writer
        .execute_batch(
            "PRAGMA journal_mode = WAL; PRAGMA wal_autocheckpoint = 0;
             CREATE TABLE credential(id TEXT, integration_id TEXT, label TEXT, value TEXT, active INTEGER);
             INSERT INTO credential VALUES ('1','nearai','NEAR','{\"type\":\"key\",\"key\":\"sk-wal-12345678\"}',1);",
        )
        .unwrap();
    let before = fs::read(&db_path).unwrap();

    let found = discover_host_provider_configs(dir.path());
    assert!(
        found.iter().any(|i| i.preview.id == "opencode-cred:nearai"),
        "{found:?}"
    );
    assert_eq!(
        fs::read(&db_path).unwrap(),
        before,
        "the main database file is untouched"
    );
    drop(writer);
}

#[test]
fn discovers_migrated_null_active_credentials_and_opencode_db_override() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let custom_db = home.join("custom-location/opencode.db");
    fs::create_dir_all(custom_db.parent().unwrap()).unwrap();
    run_sqlite_fixture(
        &custom_db,
        "CREATE TABLE credential(id TEXT PRIMARY KEY, integration_id TEXT, label TEXT, value TEXT, active INTEGER);
         INSERT INTO credential VALUES
           ('legacy-1', 'anthropic', 'Migrated Legacy', '{\"type\":\"key\",\"key\":\"sk-ant-legacy-null-1111\"}', NULL),
           ('legacy-2', 'openai', 'Old OpenAI', '{\"type\":\"key\",\"key\":\"sk-oai-old-null-2222\"}', NULL),
           ('active-2', 'openai', 'Active OpenAI', '{\"type\":\"key\",\"key\":\"sk-oai-active-3333\"}', 1),
           ('inactive-3', 'xai', 'Disabled', '{\"type\":\"key\",\"key\":\"sk-xai-disabled-4444\"}', 0);",
    );

    let env = HostDiscoverEnv {
        opencode_db: Some(custom_db),
        ..HostDiscoverEnv::default()
    };
    let found = discover_host_provider_configs_with_env(home, &env);
    assert_eq!(found.len(), 2);
    assert_no_secrets_leaked(
        &found,
        &[
            "sk-ant-legacy-null-1111",
            "sk-oai-old-null-2222",
            "sk-oai-active-3333",
            "sk-xai-disabled-4444",
        ],
    );

    let ant = found
        .iter()
        .find(|i| i.preview.id == "opencode-cred:anthropic")
        .unwrap();
    assert_eq!(ant.preview.harness, "opencode");
    assert_eq!(ant.provider, Some(Provider::Anthropic));
    assert_eq!(ant.api_key.as_ref().unwrap().expose(), "sk-ant-legacy-null-1111");

    // Active row takes precedence over active IS NULL row for the same integration_id.
    let oai = found
        .iter()
        .find(|i| i.preview.id == "opencode-cred:openai")
        .unwrap();
    assert_eq!(oai.api_key.as_ref().unwrap().expose(), "sk-oai-active-3333");
}

#[test]
fn canonical_opencode_url_keeps_nearai_as_secret_var_and_custom_proxy_as_own_model() {
    let dir = tempfile::tempdir().unwrap();
    let (cfg_dir, share) = (dir.path().join(".config/opencode"), dir.path().join(".local/share/opencode"));
    fs::create_dir_all(&cfg_dir).unwrap();
    fs::create_dir_all(&share).unwrap();
    let cfg = concat!(
        r#"{"provider":{"nearai":{"options":{"baseURL":"https://cloud-api.near.ai/v1"}},"#,
        r#""near-ai":{"options":{"baseURL":"https://cloud-api.near.ai/v1","apiKey":"sk-near-a111"}},"#,
        r#""near-cloud":{"options":{"apiKey":"sk-near-c222"}}}}"#,
    );
    fs::write(cfg_dir.join("opencode.json"), cfg).unwrap();
    fs::write(share.join("auth.json"), r#"{"nearai":{"type":"api","key":"sk-near-auth33"}}"#).unwrap();
    let found = discover_host_provider_configs(dir.path());
    assert!(!found.iter().any(|i| i.preview.id == "opencode:nearai"));
    for id in ["opencode-cred:nearai", "opencode:near-ai", "opencode:near-cloud"] {
        let item = found.iter().find(|i| i.preview.id == id).unwrap();
        assert_eq!(item.preview.destination, HostConfigDestination::SecretVariable);
        assert_eq!(item.secret_vars[0].0.as_str(), "NEARAI_API_KEY");
    }
    let p = parse::parse_opencode(r#"{"provider":{"nearai":{"baseURL":"https://my-proxy.example/v1"}}}"#);
    assert_eq!(p[0].preview.destination, HostConfigDestination::OwnModel);
    assert_eq!(p[0].preview.base_url.as_deref(), Some("https://my-proxy.example/v1"));
}
