use super::*;

fn h(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

fn seen<'a>(
    path: &'a str,
    req_h: &'a [(String, String)],
    req: &'a [u8],
    resp_h: &'a [(String, String)],
    resp: &'a [u8],
) -> Seen<'a> {
    Seen {
        host: "api.example.com",
        provider: "Example".into(),
        method: "POST",
        path,
        request_headers: req_h,
        request_body: req,
        status: Some(200),
        response_headers: resp_h,
        response_body: resp,
        ..Seen::default()
    }
}

const SSE: &str = "text/event-stream; charset=utf-8";

#[test]
fn an_anthropic_stream_is_counted_and_assembled_into_its_message() {
    let req_h = h(&[
        ("user-agent", "claude-cli/2.1.337 (external, cli)"),
        ("x-api-key", "sk-ant-secret"),
    ]);
    let resp_h = h(&[("content-type", SSE)]);
    let body = r#"{"model":"claude-x","max_tokens":1024,"messages":[]}"#;
    let stream = concat!(
        "event: message_start\n",
        r#"data: {"type":"message_start","message":{"id":"m1","model":"claude-opus-5","role":"assistant","content":[],"usage":{"input_tokens":12,"cache_creation_input_tokens":100,"cache_read_input_tokens":2000,"output_tokens":1}}}"#,
        "\n\nevent: content_block_start\n",
        r#"data: {"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
        "\n\n",
        r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hel"}}"#,
        "\n\n",
        r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"lo"}}"#,
        "\n\n",
        r#"data: {"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"t","name":"Read","input":{}}}"#,
        "\n\n",
        r#"data: {"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"path\":"}}"#,
        "\n\n",
        r#"data: {"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"\"a.rs\"}"}}"#,
        "\n\n",
        r#"data: {"type":"content_block_stop","index":1}"#,
        "\n\n",
        r#"data: {"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":42}}"#,
        "\n\n",
        r#"data: {"type":"message_stop"}"#,
        "\n\n"
    );
    let e = record(&seen(
        "/v1/messages?beta=true",
        &req_h,
        body.as_bytes(),
        &resp_h,
        stream.as_bytes(),
    ));
    let r = &e.row;
    assert_eq!(r.tool, "Claude Code");
    assert_eq!(r.model.as_deref(), Some("claude-opus-5"));
    assert_eq!(
        r.usage,
        Usage {
            input: Some(12),
            output: Some(42),
            cache_read: Some(2000),
            cache_write: Some(100)
        }
    );
    assert_eq!(r.stop.as_deref(), Some("tool_use"));
    assert_eq!(r.outcome, Outcome::Done);
    assert!(r.stream);
    assert_eq!(e.response.events, Some(10));
    let msg: serde_json::Value = serde_json::from_str(&e.response.text).unwrap();
    assert_eq!(msg["content"][0]["text"], "Hello");
    assert_eq!(msg["content"][1]["input"]["path"], "a.rs");
    assert!(!format!("{e:?}").contains("sk-ant-secret"));
}

#[test]
fn a_stream_cut_short_is_broken_with_what_had_come() {
    let resp_h = h(&[("content-type", SSE)]);
    let stream = concat!(
        r#"data: {"type":"message_start","message":{"model":"m","content":[],"usage":{"input_tokens":5}}}"#,
        "\n\n"
    );
    let e = record(&seen("/v1/messages", &[], b"{}", &resp_h, stream.as_bytes()));
    assert_eq!(e.row.outcome, Outcome::Broken);
    assert_eq!(e.row.usage.input, Some(5));
}

#[test]
fn an_openai_responses_stream_counts_input_without_its_cache() {
    let req_h = h(&[("user-agent", "codex_cli_rs/0.174.0 (Debian 13; aarch64) xterm")]);
    let resp_h = h(&[("content-type", "text/event-stream")]);
    let stream = concat!(
        "event: response.created\n",
        r#"data: {"type":"response.created","response":{"id":"r","model":"gpt-5"}}"#,
        "\n\nevent: response.output_text.delta\n",
        r#"data: {"type":"response.output_text.delta","delta":"Hi"}"#,
        "\n\nevent: response.completed\n",
        r#"data: {"type":"response.completed","response":{"id":"r","model":"gpt-5.1","status":"completed","usage":{"input_tokens":1000,"input_tokens_details":{"cached_tokens":800},"output_tokens":7}}}"#,
        "\n\n"
    );
    let e = record(&seen(
        "/v1/responses",
        &req_h,
        br#"{"model":"gpt-5"}"#,
        &resp_h,
        stream.as_bytes(),
    ));
    assert_eq!(e.row.tool, "Codex CLI");
    assert_eq!(e.row.model.as_deref(), Some("gpt-5.1"));
    assert_eq!(e.row.usage.input, Some(200));
    assert_eq!(e.row.usage.cache_read, Some(800));
    assert_eq!(e.row.usage.output, Some(7));
    assert_eq!(e.row.stop.as_deref(), Some("completed"));
}

#[test]
fn a_chat_completions_stream_assembles_text_and_tool_calls() {
    let resp_h = h(&[("content-type", SSE)]);
    let stream = concat!(
        r#"data: {"id":"c","model":"deepseek-v4","choices":[{"index":0,"delta":{"role":"assistant","content":"A"}}]}"#,
        "\n\n",
        r#"data: {"id":"c","model":"deepseek-v4","choices":[{"index":0,"delta":{"content":"B","tool_calls":[{"index":0,"id":"x","function":{"name":"ls","arguments":"{\"a\""}}]}}]}"#,
        "\n\n",
        r#"data: {"id":"c","choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":":1}"}}]},"finish_reason":"tool_calls"}],"usage":{"prompt_tokens":50,"completion_tokens":9,"prompt_tokens_details":{"cached_tokens":10}}}"#,
        "\n\ndata: [DONE]\n\n"
    );
    let e = record(&seen(
        "/api/v1/chat/completions",
        &[],
        b"{}",
        &resp_h,
        stream.as_bytes(),
    ));
    assert_eq!(e.row.model.as_deref(), Some("deepseek-v4"));
    assert_eq!(
        e.row.usage,
        Usage {
            input: Some(40),
            output: Some(9),
            cache_read: Some(10),
            cache_write: None
        }
    );
    assert_eq!(e.row.stop.as_deref(), Some("tool_calls"));
    assert_eq!(e.row.outcome, Outcome::Done);
    let msg: serde_json::Value = serde_json::from_str(&e.response.text).unwrap();
    assert_eq!(msg["choices"][0]["message"]["content"], "AB");
    assert_eq!(
        msg["choices"][0]["message"]["tool_calls"][0]["function"]["arguments"],
        "{\"a\":1}"
    );
}

#[test]
fn a_gemini_stream_takes_the_model_and_counts_thinking_as_output() {
    let resp_h = h(&[("content-type", SSE)]);
    let stream = concat!(
        r#"data: {"candidates":[{"content":{"role":"model","parts":[{"text":"Hel"}]}}],"modelVersion":"gemini-3-pro"}"#,
        "\r\n\r\n",
        r#"data: {"candidates":[{"content":{"role":"model","parts":[{"text":"lo"}]},"finishReason":"STOP"}],"usageMetadata":{"promptTokenCount":30,"cachedContentTokenCount":20,"candidatesTokenCount":4,"thoughtsTokenCount":6},"modelVersion":"gemini-3-pro"}"#,
        "\r\n\r\n"
    );
    let path = "/v1beta/models/gemini-3-pro:streamGenerateContent?alt=sse&key=AIzaSECRET";
    let e = record(&seen(path, &[], b"{}", &resp_h, stream.as_bytes()));
    assert_eq!(e.row.model.as_deref(), Some("gemini-3-pro"));
    assert_eq!(
        e.row.usage,
        Usage {
            input: Some(10),
            output: Some(10),
            cache_read: Some(20),
            cache_write: None
        }
    );
    assert_eq!(e.row.stop.as_deref(), Some("STOP"));
    assert!(!e.row.path.contains("AIzaSECRET"));
    let msg: serde_json::Value = serde_json::from_str(&e.response.text).unwrap();
    assert_eq!(msg["candidates"][0]["content"]["parts"][0]["text"], "Hello");
}

#[test]
fn a_plain_json_answer_is_read_and_the_request_model_fills_in() {
    let resp_h = h(&[("content-type", "application/json")]);
    let answer = br#"{"usage":{"input_tokens":3,"output_tokens":4},"stop_reason":"end_turn"}"#;
    let e = record(&seen(
        "/v1/messages",
        &[],
        br#"{"model":"claude-haiku"}"#,
        &resp_h,
        answer,
    ));
    assert_eq!(e.row.model.as_deref(), Some("claude-haiku"));
    assert_eq!(e.row.usage.output, Some(4));
    assert!(!e.row.stream);
    assert!(e.response.json);
}

#[test]
fn secrets_are_redacted_and_counts_are_not() {
    let req_h = h(&[
        ("Authorization", "Bearer sk-1"),
        ("x-api-key", "sk-2"),
        ("x-goog-api-key", "sk-3"),
        ("Cookie", "a=b"),
        ("anthropic-ratelimit-tokens-remaining", "900"),
        ("content-type", "application/json"),
    ]);
    let body = br#"{"model":"m","max_tokens":5,"api_key":"sk-4","nested":[{"refreshToken":"sk-5","accessToken":"sk-6"}],"auth":{"type":"oauth"}}"#;
    let e = record(&seen("/v1/x?api_key=sk-7&beta=1", &req_h, body, &[], b""));
    let all = format!("{e:?}");
    for s in ["sk-1", "sk-2", "sk-3", "a=b", "sk-4", "sk-5", "sk-6", "sk-7"] {
        assert!(!all.contains(s), "{s} leaked");
    }
    assert!(all.contains("900") && all.contains("max_tokens") && !all.contains("oauth"));
    assert_eq!(e.row.path, "/v1/x?api_key=[redacted]&beta=1");
}

#[test]
fn a_long_body_is_cut_and_says_so() {
    let long = "x".repeat(BODY_KEPT + 10);
    let e = record(&seen("/v1/messages", &[], long.as_bytes(), &[], b""));
    assert!(e.request.cut);
    assert_eq!(e.request.text.len(), BODY_KEPT);
    assert_eq!(e.row.outcome, Outcome::Done);
}

#[test]
fn tools_are_named_by_their_user_agents() {
    assert_eq!(tool_of("claude-cli/2.1.337 (external, cli)"), "Claude Code");
    assert_eq!(tool_of("opencode/2.2.5 ai-sdk/5"), "OpenCode");
    assert_eq!(tool_of("curl/8.14.1"), "curl");
    assert_eq!(tool_of(""), "unknown");
}

#[test]
fn watched_hosts_are_the_model_apis_and_endpoints_with_passing_ones_last() {
    let list = watched_hosts(&[]);
    let open: Vec<&str> = list.iter().filter(|w| w.open).map(|w| w.host.as_str()).collect();
    assert!(open.contains(&"api.anthropic.com") && open.contains(&"openrouter.ai"));
    assert!(open.contains(&"cloud-api.near.ai"));
    assert!(!open.contains(&"chatgpt.com") && !open.contains(&"claude.ai"));
    assert!(list.iter().any(|w| w.host == "chatgpt.com" && !w.open));
    assert_eq!(provider_of("API.Anthropic.com", &[]), "Anthropic");
    assert_eq!(provider_of("cloud-api.near.ai", &[]), "NEAR AI Cloud");
    assert_eq!(provider_of("CLOUD-API.NEAR.AI", &[]), "NEAR AI Cloud");
    assert_eq!(provider_of("odd.example", &[]), "odd.example");
}

#[test]
fn dialects_come_from_the_path() {
    assert_eq!(Dialect::of("/v1/messages?beta=true"), Dialect::Anthropic);
    assert_eq!(Dialect::of("/backend-api/codex/responses"), Dialect::Responses);
    assert_eq!(Dialect::of("/v1/chat/completions"), Dialect::Chat);
    assert_eq!(Dialect::of("/v1beta/models/g:generateContent"), Dialect::Gemini);
    assert_eq!(Dialect::of("/v1/models"), Dialect::Other);
}

#[test]
fn settings_default_to_off_and_preserve_explicit_on() {
    let s: JournalSettings = serde_json::from_str("{}").unwrap();
    assert_eq!(
        s,
        JournalSettings {
            on: false,
            keep: false
        }
    );
    assert!(s.is_default());

    let explicit_on: JournalSettings = serde_json::from_str(r#"{"on":true}"#).unwrap();
    assert_eq!(
        explicit_on,
        JournalSettings {
            on: true,
            keep: false
        }
    );
    assert!(!explicit_on.is_default());

    let kept: JournalSettings = serde_json::from_str(r#"{"on":true,"keep":true}"#).unwrap();
    assert_eq!(kept, JournalSettings { on: true, keep: true });
    let roundtrip: JournalSettings = serde_json::from_str(&serde_json::to_string(&kept).unwrap()).unwrap();
    assert_eq!(roundtrip, kept);
}

#[test]
fn bodies_that_are_not_json_are_redacted_too_and_long_words_capped() {
    let own = "own-secret-value-42";
    let resp_h = h(&[("content-type", SSE)]);
    let form = format!("grant=x&note=see KEY={own} and sk-ant-api03-0123456789abcdef");
    let stream = format!("data: not json {own}\n\n");
    let mut s = seen("/v1/messages", &[], form.as_bytes(), &resp_h, stream.as_bytes());
    s.redactor = Redactor::new([own.to_owned()]);
    let all = format!("{:?}", record(&s));
    assert!(!all.contains(own) && !all.contains("sk-ant-api03"), "{all}");
    let long = format!(r#"{{"model":"{}"}}"#, "m".repeat(5000));
    let e = record(&seen("/v1/messages", &[], long.as_bytes(), &[], b""));
    assert_eq!(e.row.model.map(|m| m.len()), Some(read::WORD_MAX));
}

#[test]
fn out_of_range_stream_indices_are_skipped_without_growing_vectors() {
    let resp_h = h(&[("content-type", SSE)]);
    let huge = u64::MAX;
    let stream = format!(
        "data: {{\"id\":\"c\",\"choices\":[{{\"index\":1000000,\"delta\":{{\"content\":\"skip\"}}}},{{\"index\":{huge},\"delta\":{{\"content\":\"skip\"}}}},{{\"index\":0,\"delta\":{{\"content\":\"ok\",\"tool_calls\":[{{\"index\":1000000,\"function\":{{\"name\":\"bad\"}}}},{{\"index\":{huge},\"function\":{{\"name\":\"bad\"}}}},{{\"index\":0,\"id\":\"t1\",\"function\":{{\"name\":\"ls\",\"arguments\":\"{{}}\"}}}}]}}}}]}}\n\ndata: [DONE]\n\n"
    );
    let e = record(&seen(
        "/v1/chat/completions",
        &[],
        b"{}",
        &resp_h,
        stream.as_bytes(),
    ));
    let msg: serde_json::Value = serde_json::from_str(&e.response.text).unwrap();
    assert_eq!(msg["choices"].as_array().map(Vec::len), Some(1));
    assert_eq!(msg["choices"][0]["message"]["content"], "ok");
    let calls = msg["choices"][0]["message"]["tool_calls"].as_array().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0]["function"]["name"], "ls");
}

#[test]
fn watched_hosts_excludes_public_ip_literal_endpoints() {
    use crate::endpoint::{Endpoint, EndpointKind, EndpointName, EndpointUrl};
    let ep = |name: &str, url: &str| {
        Endpoint::new(
            EndpointName::try_from(name.to_owned()).unwrap(),
            EndpointKind::OpenAi,
            EndpointUrl::try_from(url.to_owned()).unwrap(),
            Vec::new(),
        )
        .unwrap()
    };
    let endpoints = [
        ep("by-name", "https://api.custom.example/v1"),
        ep("by-ip", "https://93.184.215.14/v1"),
    ];
    let list = watched_hosts(&endpoints);
    assert!(list.iter().any(|w| w.host == "api.custom.example" && w.open));
    assert!(!list.iter().any(|w| w.host == "93.184.215.14"));
}
