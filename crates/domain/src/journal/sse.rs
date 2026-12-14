//! A streamed answer (server-sent events) put back together into the one message
//! it carried, in the shape the same API answers without a stream.

use serde_json::{Map, Value, json};

use super::read::Dialect;

/// Choices and tool calls per choice kept when assembling a stream: an
/// out-of-range index is skipped rather than growing the vector to it.
const CHOICES_MAX: usize = 64;
const TOOL_CALLS_MAX: usize = 256;

/// The stream as one message.
#[derive(Debug, Default)]
pub struct Assembled {
    pub message: Option<Value>,
    pub events: u32,
    /// Its last event came (the message's end, `[DONE]`, or a final chunk).
    pub ended: bool,
}

/// Each event's data as JSON, with its `event:` name when it had one.
fn events(body: &[u8]) -> Vec<(Option<String>, Value)> {
    let text = String::from_utf8_lossy(body);
    let mut out = Vec::new();
    let (mut name, mut data) = (None::<String>, String::new());
    let mut flush = |name: &mut Option<String>, data: &mut String| {
        if !data.is_empty() {
            let v = if data.trim() == "[DONE]" {
                Value::String("[DONE]".into())
            } else {
                serde_json::from_str(data).unwrap_or(Value::Null)
            };
            out.push((name.take(), v));
        }
        *name = None;
        data.clear();
    };
    for line in text.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.is_empty() {
            flush(&mut name, &mut data);
        } else if let Some(v) = line.strip_prefix("event:") {
            name = Some(v.trim().to_owned());
        } else if let Some(v) = line.strip_prefix("data:") {
            if !data.is_empty() {
                data.push('\n');
            }
            data.push_str(v.strip_prefix(' ').unwrap_or(v));
        }
    }
    flush(&mut name, &mut data);
    out
}

pub fn assemble(dialect: Dialect, body: &[u8]) -> Assembled {
    let list = events(body);
    let count = u32::try_from(list.len()).unwrap_or(u32::MAX);
    let (message, ended) = match dialect {
        Dialect::Anthropic => anthropic(&list),
        Dialect::Responses => responses(&list),
        Dialect::Gemini => gemini(&list),
        Dialect::Chat | Dialect::Other => chat(&list),
    };
    Assembled {
        message,
        events: count,
        ended,
    }
}

fn kind(name: Option<&String>, data: &Value) -> String {
    data.get("type")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| name.cloned())
        .unwrap_or_default()
}

fn push_str(target: &mut Value, key: &str, more: &str) {
    if let Some(m) = target.as_object_mut() {
        let now = m.get(key).and_then(Value::as_str).unwrap_or("").to_owned();
        m.insert(key.to_owned(), Value::String(now + more));
    }
}

/// Merges `from`'s fields into `into` (numbers and strings replace).
fn merge(into: &mut Value, from: &Value) {
    if let (Some(i), Some(f)) = (into.as_object_mut(), from.as_object()) {
        for (k, v) in f {
            i.insert(k.clone(), v.clone());
        }
    }
}

fn anthropic(list: &[(Option<String>, Value)]) -> (Option<Value>, bool) {
    let mut msg: Option<Value> = None;
    let mut ended = false;
    let mut partial: Vec<String> = Vec::new();
    for (name, d) in list {
        match kind(name.as_ref(), d).as_str() {
            "message_start" => msg = d.get("message").cloned(),
            "content_block_start" => {
                if let (Some(m), Some(b)) = (msg.as_mut(), d.get("content_block")) {
                    if let Some(c) = m.get_mut("content").and_then(Value::as_array_mut) {
                        c.push(b.clone());
                    }
                    partial.push(String::new());
                }
            }
            "content_block_delta" => {
                let i = d.get("index").and_then(Value::as_u64).unwrap_or(0);
                let i = usize::try_from(i).unwrap_or(usize::MAX);
                let delta = d.get("delta").cloned().unwrap_or(Value::Null);
                let Some(block) = msg
                    .as_mut()
                    .and_then(|m| m.get_mut("content"))
                    .and_then(|c| c.get_mut(i))
                else {
                    continue;
                };
                match delta.get("type").and_then(Value::as_str) {
                    Some("text_delta") => push_str(block, "text", delta["text"].as_str().unwrap_or("")),
                    Some("thinking_delta") => {
                        push_str(block, "thinking", delta["thinking"].as_str().unwrap_or(""));
                    }
                    Some("signature_delta") => merge(block, &json!({"signature": delta["signature"]})),
                    Some("input_json_delta") => {
                        if let Some(p) = partial.get_mut(i) {
                            p.push_str(delta["partial_json"].as_str().unwrap_or(""));
                        }
                    }
                    _ => {}
                }
            }
            "content_block_stop" => {
                let i = usize::try_from(d.get("index").and_then(Value::as_u64).unwrap_or(0)).unwrap_or(0);
                let text = partial.get(i).cloned().unwrap_or_default();
                if let Some(block) = msg
                    .as_mut()
                    .and_then(|m| m.get_mut("content"))
                    .and_then(|c| c.get_mut(i))
                    && !text.is_empty()
                {
                    let input = serde_json::from_str(&text).unwrap_or(Value::String(text));
                    merge(block, &json!({ "input": input }));
                }
            }
            "message_delta" => {
                if let Some(m) = msg.as_mut() {
                    if let Some(delta) = d.get("delta") {
                        merge(m, delta);
                    }
                    if let Some(u) = d.get("usage") {
                        let mut usage = m.get("usage").cloned().unwrap_or_else(|| json!({}));
                        merge(&mut usage, u);
                        merge(m, &json!({ "usage": usage }));
                    }
                }
            }
            "message_stop" => ended = true,
            "error" => {
                ended = true;
                let err = d.get("error").cloned().unwrap_or(Value::Null);
                match msg.as_mut() {
                    Some(m) => merge(m, &json!({ "error": err })),
                    None => msg = Some(json!({ "error": err })),
                }
            }
            _ => {}
        }
    }
    (msg, ended)
}

fn responses(list: &[(Option<String>, Value)]) -> (Option<Value>, bool) {
    let mut text = String::new();
    let mut started: Option<Value> = None;
    for (name, d) in list {
        match kind(name.as_ref(), d).as_str() {
            "response.completed" | "response.incomplete" | "response.failed" => {
                return (d.get("response").cloned(), true);
            }
            "response.output_text.delta" => text.push_str(d["delta"].as_str().unwrap_or("")),
            "response.created" | "response.in_progress" => started = d.get("response").cloned(),
            "error" => return (Some(d.clone()), true),
            _ => {}
        }
    }
    // Cut short: what had come, with the text so far.
    let mut msg = started.unwrap_or_else(|| json!({}));
    merge(&mut msg, &json!({ "output_text": text }));
    (Some(msg), false)
}

fn chat(list: &[(Option<String>, Value)]) -> (Option<Value>, bool) {
    let mut head = Map::new();
    let mut choices: Vec<Value> = Vec::new();
    let mut ended = false;
    for (_, d) in list {
        if d.as_str() == Some("[DONE]") {
            ended = true;
            continue;
        }
        for key in ["id", "model", "created", "system_fingerprint", "provider"] {
            if let Some(v) = d.get(key) {
                head.insert(key.into(), v.clone());
            }
        }
        if let Some(u) = d.get("usage").filter(|u| !u.is_null()) {
            head.insert("usage".into(), u.clone());
        }
        for c in d.get("choices").and_then(Value::as_array).into_iter().flatten() {
            let Ok(i) = usize::try_from(c.get("index").and_then(Value::as_u64).unwrap_or(0)) else {
                continue;
            };
            if i >= CHOICES_MAX {
                continue;
            }
            while choices.len() <= i {
                choices.push(json!({ "index": choices.len(), "message": { "role": "assistant" } }));
            }
            let choice = &mut choices[i];
            if let Some(f) = c.get("finish_reason").filter(|f| !f.is_null()) {
                merge(choice, &json!({ "finish_reason": f }));
            }
            let delta = c.get("delta").cloned().unwrap_or(Value::Null);
            let message = &mut choice["message"];
            for key in ["content", "reasoning", "reasoning_content"] {
                if let Some(t) = delta.get(key).and_then(Value::as_str) {
                    push_str(message, key, t);
                }
            }
            for call in delta
                .get("tool_calls")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                tool_call(message, call);
            }
        }
    }
    if head.is_empty() && choices.is_empty() {
        return (None, ended);
    }
    head.insert("choices".into(), Value::Array(choices));
    (Some(Value::Object(head)), ended)
}

/// One piece of a streamed tool call: the first names it, the rest add arguments.
fn tool_call(message: &mut Value, call: &Value) {
    let Ok(i) = usize::try_from(call.get("index").and_then(Value::as_u64).unwrap_or(0)) else {
        return;
    };
    if i >= TOOL_CALLS_MAX {
        return;
    }
    let Some(m) = message.as_object_mut() else { return };
    let calls = m.entry("tool_calls").or_insert_with(|| json!([]));
    let Some(calls) = calls.as_array_mut() else { return };
    while calls.len() <= i {
        calls.push(json!({ "function": { "name": "", "arguments": "" } }));
    }
    let slot = &mut calls[i];
    for key in ["id", "type"] {
        if let Some(v) = call.get(key) {
            merge(slot, &json!({ key: v }));
        }
    }
    if let Some(f) = call.get("function") {
        let target = &mut slot["function"];
        for key in ["name", "arguments"] {
            if let Some(t) = f.get(key).and_then(Value::as_str) {
                push_str(target, key, t);
            }
        }
    }
}

fn gemini(list: &[(Option<String>, Value)]) -> (Option<Value>, bool) {
    let mut msg: Option<Value> = None;
    let mut parts: Vec<Value> = Vec::new();
    let mut ended = false;
    for (_, d) in list {
        let candidate = d.get("candidates").and_then(|c| c.get(0));
        for p in candidate
            .and_then(|c| c.pointer("/content/parts"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            match (p.get("text").and_then(Value::as_str), parts.last_mut()) {
                (Some(t), Some(prev))
                    if prev.get("text").is_some() && prev.get("thought") == p.get("thought") =>
                {
                    push_str(prev, "text", t);
                }
                _ => parts.push(p.clone()),
            }
        }
        ended |= candidate.and_then(|c| c.get("finishReason")).is_some();
        let m = msg.get_or_insert_with(|| d.clone());
        merge(m, d);
    }
    if let Some(m) = msg.as_mut() {
        let finish = m.pointer("/candidates/0/finishReason").cloned();
        let mut candidate = json!({ "content": { "role": "model", "parts": parts } });
        if let Some(f) = finish {
            merge(&mut candidate, &json!({ "finishReason": f }));
        }
        merge(m, &json!({ "candidates": [candidate] }));
    }
    (msg, ended)
}
