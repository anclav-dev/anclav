use rand::SeedableRng;
use rand::rngs::StdRng;
use serde_json::json;

use super::*;
use crate::device::Device;

/// A stored profile with these harnesses, provider keys and endpoints.
fn profile(harnesses: &[&str], providers: &[&str], endpoints: &serde_json::Value) -> Profile {
    let device = Device::generate(&mut StdRng::seed_from_u64(1), "");
    let harnesses: serde_json::Map<_, _> = harnesses.iter().map(|h| ((*h).to_owned(), json!("1"))).collect();
    serde_json::from_value(json!({
        "id": "work",
        "name": "Work",
        "device": device,
        "resources": crate::Resources::default(),
        "device_revision": 1,
        "harnesses": harnesses,
        "providers": providers,
        "endpoints": endpoints,
    }))
    .unwrap()
}

fn hosts(p: &Profile) -> Vec<String> {
    needed_hosts(p)
        .into_iter()
        .map(|n| format!("{}:{}", n.host, n.port))
        .collect()
}

#[test]
fn nothing_installed_needs_nothing() {
    assert!(needed_hosts(&profile(&[], &["anthropic"], &json!([]))).is_empty());
}

#[test]
fn claude_code_needs_its_api_and_its_sign_in() {
    let p = profile(&["claude-code"], &[], &json!([]));
    assert_eq!(
        hosts(&p),
        [
            "api.anthropic.com:443",
            "claude.ai:443",
            "platform.claude.com:443",
            "claude.com:443"
        ]
    );
}

#[test]
fn a_providers_api_comes_with_its_key_and_a_shared_host_is_asked_once() {
    let p = profile(
        &["claude-code", "opencode"],
        &["anthropic", "openrouter"],
        &json!([]),
    );
    let needed = needed_hosts(&p);
    let anthropic = needed.iter().find(|n| n.host == "api.anthropic.com").unwrap();
    assert_eq!(
        anthropic.by,
        [
            NeededBy::Harness(Harness::ClaudeCode),
            NeededBy::Harness(Harness::OpenCode)
        ]
    );
    assert_eq!(needed.iter().filter(|n| n.host == "api.anthropic.com").count(), 1);
    assert!(needed.iter().any(|n| n.host == "openrouter.ai"));
    // OpenCode reads every provider's key, but only the kept ones are needed.
    assert!(!needed.iter().any(|n| n.host == "api.openai.com"));
}

#[test]
fn endpoints_on_the_internet_are_needed_and_local_ones_are_not() {
    let p = profile(
        &[],
        &[],
        &json!([
            {"name": "corp", "kind": "openai-compatible", "url": "https://llm.example.com:8443/v1", "models": []},
            {"name": "home", "kind": "local", "url": "http://127.0.0.1:11434/v1", "models": []},
        ]),
    );
    let needed = needed_hosts(&p);
    assert_eq!(hosts(&p), ["llm.example.com:8443"]);
    assert!(matches!(&needed[0].by[0], NeededBy::Endpoint(name) if name.as_str() == "corp"));
}
