use super::*;
use crate::harness::{Credential, Harness, install_plan};
use crate::privacy::{BlockedBy, PresetChange, Presets};
use crate::secrets::ProfileSecrets;

const KEY: &str = "sk-endpoint-secret-0042";

fn name(s: &str) -> EndpointName {
    EndpointName::try_from(s.to_owned()).unwrap()
}

fn url(s: &str) -> EndpointUrl {
    EndpointUrl::try_from(s.to_owned()).unwrap()
}

fn model(s: &str) -> ModelId {
    ModelId::try_from(s.to_owned()).unwrap()
}

fn endpoint(n: &str, kind: EndpointKind, u: &str, models: &[&str]) -> Endpoint {
    Endpoint::new(name(n), kind, url(u), models.iter().map(|m| model(m)).collect()).unwrap()
}

fn all_three() -> Vec<Endpoint> {
    vec![
        endpoint(
            "deep-seek",
            EndpointKind::OpenAi,
            "https://api.deepseek.com/v1/",
            &["deepseek-chat"],
        ),
        endpoint(
            "kimi-anth",
            EndpointKind::Anthropic,
            "https://api.moonshot.ai/anthropic",
            &["kimi-k2"],
        ),
        endpoint(
            "router",
            EndpointKind::OpenRouter,
            "https://openrouter.ai/api/v1",
            &["qwen/qwen3-coder:free"],
        ),
    ]
}

#[test]
fn names_are_plain_and_never_a_providers_or_codexs() {
    assert_eq!(name("deep-seek").key_var().as_str(), "DEEP_SEEK_API_KEY");
    for bad in ["", "Deep", "1st", "a_b", "-a", &"a".repeat(33)] {
        assert_eq!(
            EndpointName::try_from(bad.to_owned()),
            Err(EndpointError::BadName),
            "{bad:?}"
        );
    }
    // A provider's id, a variable a provider's key is set as, Codex's own ids.
    for taken in [
        "anthropic",
        "openrouter",
        "gemini",
        "codex",
        "ollama",
        "amazon-bedrock",
    ] {
        assert!(
            matches!(
                EndpointName::try_from(taken.to_owned()),
                Err(EndpointError::Reserved(_))
            ),
            "{taken}"
        );
    }
}

#[test]
fn urls_are_https_on_a_host_the_exit_reaches() {
    assert_eq!(
        url("https://API.example.com/v1/").as_str(),
        "https://api.example.com/v1"
    );
    assert_eq!(url("https://api.example.com:8443/v1").host(), "api.example.com");
    assert_eq!(url("https://1.2.3.4/v1").host(), "1.2.3.4");
    for bad in [
        "https://user:pw@api.example.com",
        "https://api.example.com/v1?x=1",
        "https://api.example.com/v1#a",
        "https://nodots",
        "https://api.example.com:0",
        "https://api.example.com/a b",
        "https://api.example.com/a'b",
    ] {
        assert!(
            matches!(
                EndpointUrl::try_from(bad.to_owned()),
                Err(EndpointError::BadUrl(_))
            ),
            "{bad}"
        );
    }
    for local in [
        "https://localhost:8080/v1",
        "https://192.168.1.10/v1",
        "https://127.0.0.1/v1",
        "https://printer.local/v1",
        "https://[::1]/v1",
    ] {
        assert!(
            matches!(
                EndpointUrl::try_from(local.to_owned()),
                Err(EndpointError::Local(_) | EndpointError::BadUrl(_))
            ),
            "{local}"
        );
    }
    assert!(matches!(
        EndpointUrl::try_from("https://10.0.0.2/v1".to_owned()),
        Err(EndpointError::Local(_))
    ));
}

#[test]
fn models_are_plain_and_kept_once_in_order() {
    let e = endpoint(
        "deep-seek",
        EndpointKind::OpenAi,
        "https://a.example/v1",
        &["b", "a", "b"],
    );
    let ids: Vec<&str> = e.models.iter().map(ModelId::as_str).collect();
    assert_eq!(ids, ["b", "a"]);
    for bad in ["", "-x", "a b", "a\"b", "a'b", &"m".repeat(129)] {
        assert!(ModelId::try_from(bad.to_owned()).is_err(), "{bad:?}");
    }
    let stored = serde_json::to_string(&e).unwrap();
    assert_eq!(serde_json::from_str::<Endpoint>(&stored).unwrap(), e);
    let bad = stored.replace("https://a.example/v1", "http://a.example/v1");
    assert!(serde_json::from_str::<Endpoint>(&bad).is_err());
}

#[test]
fn a_profile_keeps_each_name_once_and_a_bounded_count() {
    let list = add_endpoint(&[], all_three().remove(0)).unwrap();
    assert_eq!(
        add_endpoint(&list, all_three().remove(0)),
        Err(EndpointError::Taken("deep-seek".into()))
    );
    let many: Vec<Endpoint> = (0..ENDPOINTS_MAX)
        .map(|i| endpoint(&format!("e{i}"), EndpointKind::OpenAi, "https://a.example", &[]))
        .collect();
    assert_eq!(
        add_endpoint(&many, all_three().remove(0)),
        Err(EndpointError::TooMany)
    );
    assert!(endpoint_named(&list, &name("router")).is_err());
}

#[test]
fn opencode_gets_every_endpoint_and_names_the_key_only() {
    let [opencode, codex, kimi] = harness_configs(&all_three());
    assert_eq!(opencode.path, "/etc/opencode/opencode.json");
    let text = opencode.content.unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    let ds = &v["providers"]["deep-seek"];
    assert_eq!(ds["package"], "@opencode/ai/providers/openai-compatible");
    assert_eq!(ds["env"], serde_json::json!(["DEEP_SEEK_API_KEY"]));
    assert_eq!(ds["settings"]["baseURL"], "https://api.deepseek.com/v1");
    assert!(ds["models"]["deepseek-chat"].is_object());
    let anth = &v["providers"]["kimi-anth"];
    assert_eq!(anth["package"], "@opencode/ai/providers/anthropic-compatible");
    assert_eq!(
        anth["settings"]["baseURL"],
        "https://api.moonshot.ai/anthropic/v1"
    );
    assert_eq!(
        v["providers"]["router"]["package"],
        "@opencode/ai/providers/openrouter"
    );
    assert!(!text.contains(KEY));
    assert_eq!(codex.path, "/etc/codex/config.toml");
    assert_eq!(kimi.path, "/etc/kimi-code/config.toml");
    assert!(kimi.content.unwrap().contains("[providers.deep-seek]"));
}

#[test]
fn codex_gets_the_openai_compatible_ones_by_variable() {
    let [_, codex, _] = harness_configs(&all_three());
    let text = codex.content.unwrap();
    assert_eq!(
        text,
        "[model_providers.deep-seek]\nname = \"deep-seek\"\nbase_url = \"https://api.deepseek.com/v1\"\n\
         env_key = \"DEEP_SEEK_API_KEY\"\n\n[model_providers.router]\nname = \"router\"\n\
         base_url = \"https://openrouter.ai/api/v1\"\nenv_key = \"ROUTER_API_KEY\"\n"
    );
    assert!(!text.contains("kimi-anth") && !text.contains(KEY));
    // Nothing to write: the files go.
    assert!(harness_configs(&[]).iter().all(|f| f.content.is_none()));
    let only_anthropic = &all_three()[1..2];
    assert!(harness_configs(only_anthropic)[1].content.is_none());
}

#[test]
fn claude_code_on_an_endpoint_runs_without_the_anthropic_key_and_with_its_own_by_name() {
    let e = &all_three()[1];
    let plan = install_plan(Harness::ClaudeCode, Credential::Key, Some(e)).unwrap();
    let launcher = plan[0]
        .launcher("/opt/harness/claude-code/2.1.337/claude")
        .unwrap();
    assert!(launcher.contains("unset ANTHROPIC_API_KEY\n"), "{launcher}");
    assert!(launcher.contains("export ANTHROPIC_BASE_URL='https://api.moonshot.ai/anthropic'\n"));
    assert!(launcher.contains("export ANTHROPIC_AUTH_TOKEN=\"$KIMI_ANTH_API_KEY\"\n"));
    assert!(launcher.contains("export ANTHROPIC_DEFAULT_HAIKU_MODEL='kimi-k2'\n"));
    assert!(launcher.ends_with("exec /opt/harness/claude-code/2.1.337/claude \"$@\"\n"));
    // Decoded again in the guest: the same plan.
    let wire = serde_json::to_string(&plan).unwrap();
    assert_eq!(serde_json::from_str::<Vec<crate::Install>>(&wire).unwrap(), plan);
    let forged = wire.replace("kimi-k2", "k'; rm -rf /'");
    assert!(serde_json::from_str::<Vec<crate::Install>>(&forged).is_err());
    // Signed in, the endpoint does not matter.
    let signed = install_plan(Harness::ClaudeCode, Credential::SignIn, Some(e)).unwrap();
    assert!(signed[0].with.is_empty());
}

#[test]
fn an_endpoints_key_is_a_session_variable_of_its_own() {
    let mut s = ProfileSecrets::default();
    s.endpoints
        .insert(name("deep-seek"), ApiKey::try_from(KEY.to_owned()).unwrap());
    let vars = s.sessions();
    assert_eq!(vars.len(), 1);
    assert_eq!(vars[0].name, "DEEP_SEEK_API_KEY");
    assert_eq!(vars[0].value.expose(), KEY);
    let stored = serde_json::to_string(&s).unwrap();
    assert_eq!(serde_json::from_str::<ProfileSecrets>(&stored).unwrap(), s);
}

#[test]
fn model_lists_of_both_apis_read_plain_ids() {
    let body = br#"{"object":"list","data":[{"id":"gpt-x"},{"id":"bad id"},{"id":"gpt-x"},{"id":"claude-y"}],"has_more":false}"#;
    let ids: Vec<String> = parse_model_list(body)
        .unwrap()
        .into_iter()
        .map(String::from)
        .collect();
    assert_eq!(ids, ["gpt-x", "claude-y"]);
    assert_eq!(parse_model_list(b"<html>"), Err(EndpointError::BadList));
    assert_eq!(parse_model_list(br#"{"models":[]}"#), Err(EndpointError::BadList));
    let anth = endpoint(
        "anth",
        EndpointKind::Anthropic,
        "https://a.example/anthropic",
        &[],
    );
    assert_eq!(
        anth.models_url(),
        "https://a.example/anthropic/v1/models?limit=1000"
    );
    let open = endpoint("open", EndpointKind::OpenAi, "https://a.example/v1", &[]);
    assert_eq!(open.models_url(), "https://a.example/v1/models");
}

#[test]
fn a_server_of_this_computer_or_its_network_is_reached_by_its_route_only() {
    let ollama = endpoint("lm", EndpointKind::Local, "http://localhost:11434/v1", &["qwen3"]);
    assert_eq!(ollama.url.as_str(), "http://127.0.0.1:11434/v1");
    assert_eq!(ollama.guest_url(), "http://lm.models.internal:11434/v1");
    assert_eq!(ollama.models_url(), "http://lm.models.internal:11434/v1/models");
    let route = ollama.local_route().unwrap();
    assert_eq!((route.name.as_str(), route.port), ("lm.models.internal", 11434));
    assert_eq!(route.to.to_string(), "127.0.0.1:11434");
    let box_ = endpoint("gpu-box", EndpointKind::Lan, "http://192.168.1.20:8080/v1", &[]);
    assert_eq!(box_.local_route().unwrap().to.to_string(), "192.168.1.20:8080");
    assert!(all_three().iter().all(|e| e.local_route().is_none()));

    // The URL must be where the kind says; plain http only there, with a port.
    let wrong = |kind, u: &str| Endpoint::new(name("x"), kind, url(u), vec![]).unwrap_err();
    assert!(matches!(
        wrong(EndpointKind::Local, "http://192.168.1.20:80"),
        EndpointError::WrongPlace { .. }
    ));
    assert!(matches!(
        wrong(EndpointKind::Lan, "http://127.0.0.1:80"),
        EndpointError::WrongPlace { .. }
    ));
    assert!(matches!(
        wrong(EndpointKind::OpenAi, "http://127.0.0.1:80"),
        EndpointError::WrongPlace { .. }
    ));
    for plain in [
        "http://api.example.com/v1",
        "http://192.168.1.20/v1",
        "http://8.8.8.8:80",
    ] {
        assert!(
            matches!(
                EndpointUrl::try_from(plain.to_owned()),
                Err(EndpointError::Plain(_))
            ),
            "{plain}"
        );
    }
    // One port of the gateway, one route.
    let list = add_endpoint(&[], ollama).unwrap();
    let same_port = endpoint("lms", EndpointKind::Lan, "http://10.0.0.5:11434/v1", &[]);
    assert_eq!(
        add_endpoint(&list, same_port),
        Err(EndpointError::PortTaken(11434))
    );

    let [opencode, codex, _] = harness_configs(&list);
    assert!(
        opencode
            .content
            .unwrap()
            .contains("http://lm.models.internal:11434/v1")
    );
    assert!(
        codex
            .content
            .unwrap()
            .contains("base_url = \"http://lm.models.internal:11434/v1\"")
    );
}

#[test]
fn a_host_the_block_list_refuses_is_told() {
    let mut presets = Presets::default();
    presets
        .apply(PresetChange::Block {
            host: crate::BlockedHost::listed("models.example").unwrap(),
        })
        .unwrap();
    assert_eq!(
        presets.blocking(url("https://api.models.example/v1").host()),
        Some(BlockedBy::List)
    );
    assert_eq!(presets.blocking("api.deepseek.com"), None);
}

#[test]
fn gemini_endpoints_and_custom_headers_wire_cleanly() {
    let hdrs = vec![
        EndpointHeader::new("X-Gateway-Tenant", "team-alpha").unwrap(),
        EndpointHeader::new("X-Region", "eu-west-1").unwrap(),
    ];
    let anth = endpoint(
        "gw-claude",
        EndpointKind::Anthropic,
        "https://gw.example.com/anthropic",
        &["claude-sonnet-4-6"],
    )
    .with_headers(hdrs.clone())
    .unwrap();
    let gemini = endpoint(
        "gw-gemini",
        EndpointKind::Gemini,
        "https://gw.example.com/gemini",
        &["gemini-2.5-pro"],
    )
    .with_headers(hdrs)
    .unwrap();
    assert_eq!(gemini.models_url(), "https://gw.example.com/gemini/v1beta/models");
    let gem_models = parse_model_list_for(
        EndpointKind::Gemini,
        br#"{"models":[{"name":"models/gemini-2.5-pro"},{"name":"models/gemini-2.5-flash"}]}"#,
    )
    .unwrap();
    assert_eq!(
        gem_models.into_iter().map(String::from).collect::<Vec<_>>(),
        ["gemini-2.5-pro", "gemini-2.5-flash"]
    );
    let [opencode, codex, kimi] = harness_configs(&[anth.clone(), gemini]);
    let oc: serde_json::Value = serde_json::from_str(&opencode.content.unwrap()).unwrap();
    assert_eq!(
        oc["providers"]["gw-gemini"]["package"],
        "@opencode/ai/providers/google"
    );
    assert_eq!(
        oc["providers"]["gw-gemini"]["settings"]["headers"]["X-Gateway-Tenant"],
        "team-alpha"
    );
    assert!(codex.content.is_none());
    let kimi_text = kimi.content.unwrap();
    assert!(kimi_text.contains("[providers.gw-claude]"));
    assert!(!kimi_text.contains("gw-gemini"));
    let plan = install_plan(Harness::ClaudeCode, Credential::Key, Some(&anth)).unwrap();
    let launcher = plan[0].launcher("/opt/harness/claude-code/1/claude").unwrap();
    assert!(
        launcher.contains(
            "export ANTHROPIC_CUSTOM_HEADERS='X-Gateway-Tenant: team-alpha, X-Region: eu-west-1'\n"
        ),
        "{launcher}"
    );
}
