//! What a model API's request and answer say: the model, the tokens, the stop
//! reason, per dialect; the bodies as text to keep, redacted.

use serde_json::Value;

use super::Usage;
use super::redact::Redactor;
use super::sse;

/// The API a request speaks, told by its path, so an endpoint is read like the
/// provider it imitates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    /// Anthropic Messages (`/v1/messages`).
    Anthropic,
    /// `OpenAI` Responses (`/responses`).
    Responses,
    /// `OpenAI` Chat Completions and everything compatible (`/chat/completions`).
    Chat,
    /// Gemini (`:generateContent`, `:streamGenerateContent`).
    Gemini,
    Other,
}

impl Dialect {
    pub fn of(path: &str) -> Self {
        let path = path.split('?').next().unwrap_or("");
        if path.ends_with(":generateContent") || path.ends_with(":streamGenerateContent") {
            Self::Gemini
        } else if path.ends_with("/messages") {
            Self::Anthropic
        } else if path.ends_with("/responses") {
            Self::Responses
        } else if path.ends_with("/chat/completions") {
            Self::Chat
        } else {
            Self::Other
        }
    }
}

/// A body as kept: parsed JSON (redacted) or text.
#[derive(Debug)]
pub enum Text {
    Json(Value),
    Plain(String),
}

/// What one exchange said.
#[derive(Debug)]
pub struct Read {
    pub model: Option<String>,
    pub usage: Usage,
    pub stop: Option<String>,
    /// The answer reached its end (a stream its last event).
    pub ended: bool,
    pub events: Option<u32>,
    pub request: Text,
    pub response: Text,
}

/// A body as kept: its JSON (parsed once, by the caller) or its text, never
/// without its secrets.
fn kept(parsed: Option<Value>, bytes: &[u8], r: &Redactor) -> Text {
    match parsed {
        Some(mut v) => {
            r.json(&mut v);
            Text::Json(v)
        }
        None => Text::Plain(r.text(&String::from_utf8_lossy(bytes))),
    }
}

/// At most `max` characters of `s`.
pub fn capped(s: String, max: usize) -> String {
    if s.chars().count() <= max {
        s
    } else {
        s.chars().take(max).collect()
    }
}

pub fn read(
    dialect: Dialect,
    path: &str,
    request: &[u8],
    response: &[u8],
    stream: bool,
    r: &Redactor,
) -> Read {
    let asked = serde_json::from_slice::<Value>(request).ok();
    let (answer, events, ended) = if stream {
        let s = sse::assemble(dialect, response);
        (s.message, Some(s.events), s.ended)
    } else {
        let v = serde_json::from_slice::<Value>(response).ok();
        (v, None, true)
    };
    let found = answer.as_ref().map(|a| found(dialect, a)).unwrap_or_default();
    let model = found
        .model
        .or_else(|| {
            asked
                .as_ref()
                .and_then(|q| q.get("model")?.as_str().map(str::to_owned))
        })
        .or_else(|| path_model(path));
    Read {
        model: model.map(|m| capped(r.text(&m), WORD_MAX)),
        usage: found.usage,
        stop: found.stop.map(|s| capped(r.text(&s), WORD_MAX)),
        ended,
        events,
        request: kept(asked, request, r),
        response: kept(answer, response, r),
    }
}

/// Most characters of a model's name or a stop reason kept.
pub const WORD_MAX: usize = 200;

/// Gemini names the model in the path: `…/models/<model>:generateContent`.
fn path_model(path: &str) -> Option<String> {
    let path = path.split('?').next()?;
    let (_, rest) = path.rsplit_once("/models/")?;
    let model = rest.split(':').next()?;
    (!model.is_empty()).then(|| model.to_owned())
}

#[derive(Debug, Default)]
struct Found {
    model: Option<String>,
    usage: Usage,
    stop: Option<String>,
}

fn num(v: &Value, path: &[&str]) -> Option<u64> {
    path.iter().try_fold(v, |v, k| v.get(k))?.as_u64()
}

fn string(v: &Value, key: &str) -> Option<String> {
    v.get(key)?.as_str().map(str::to_owned)
}

/// Minus what came from a cache, for providers whose input counts it.
fn uncached(total: Option<u64>, cached: Option<u64>) -> Option<u64> {
    total.map(|t| t.saturating_sub(cached.unwrap_or(0)))
}

/// The model, tokens and stop reason of a whole answer (an assembled stream is one).
fn found(dialect: Dialect, a: &Value) -> Found {
    match dialect {
        Dialect::Anthropic => Found {
            model: string(a, "model"),
            usage: Usage {
                input: num(a, &["usage", "input_tokens"]),
                output: num(a, &["usage", "output_tokens"]),
                cache_read: num(a, &["usage", "cache_read_input_tokens"]),
                cache_write: num(a, &["usage", "cache_creation_input_tokens"]),
            },
            stop: string(a, "stop_reason"),
        },
        Dialect::Responses => {
            let cached = num(a, &["usage", "input_tokens_details", "cached_tokens"]);
            Found {
                model: string(a, "model"),
                usage: Usage {
                    input: uncached(num(a, &["usage", "input_tokens"]), cached),
                    output: num(a, &["usage", "output_tokens"]),
                    cache_read: cached,
                    cache_write: None,
                },
                stop: string(a, "status"),
            }
        }
        Dialect::Chat | Dialect::Other => {
            let cached = num(a, &["usage", "prompt_tokens_details", "cached_tokens"]);
            Found {
                model: string(a, "model"),
                usage: Usage {
                    input: uncached(num(a, &["usage", "prompt_tokens"]), cached),
                    output: num(a, &["usage", "completion_tokens"]),
                    cache_read: cached,
                    cache_write: None,
                },
                stop: a
                    .get("choices")
                    .and_then(|c| c.get(0))
                    .and_then(|c| string(c, "finish_reason")),
            }
        }
        Dialect::Gemini => {
            let cached = num(a, &["usageMetadata", "cachedContentTokenCount"]);
            let shown = num(a, &["usageMetadata", "candidatesTokenCount"]);
            let thought = num(a, &["usageMetadata", "thoughtsTokenCount"]);
            Found {
                model: string(a, "modelVersion"),
                usage: Usage {
                    input: uncached(num(a, &["usageMetadata", "promptTokenCount"]), cached),
                    // Thinking is paid as output.
                    output: shown.map(|s| s + thought.unwrap_or(0)).or(thought),
                    cache_read: cached,
                    cache_write: None,
                },
                stop: a
                    .get("candidates")
                    .and_then(|c| c.get(0))
                    .and_then(|c| string(c, "finishReason")),
            }
        }
    }
}
