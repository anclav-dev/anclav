//! The agents' request journal (ADR 0025): which hosts are watched, and what one
//! request to a model API was — read from its bytes, redacted, ready to keep.

mod hosts;
mod read;
mod redact;
mod sse;
#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

pub use hosts::{WatchedHost, provider_of, tool_of, watched_hosts};
pub use read::Dialect;
pub use redact::{REDACTED, Redactor};

/// Most of a body a row keeps; a longer one is cut there and says so.
pub const BODY_KEPT: usize = 1024 * 1024;

/// The journal's settings in a profile; both apply on the next start.
/// Off by default so native TLS fingerprints remain untouched unless opted in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalSettings {
    /// Requests to the model APIs are read and listed.
    #[serde(default)]
    pub on: bool,
    /// The rows are also kept in the profile's folder, past the machine's stop.
    #[serde(default)]
    pub keep: bool,
}

impl JournalSettings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// How a row's request went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Outcome {
    /// An answer came whole (any HTTP status: see `status`).
    Done,
    /// The connection ended before the answer did.
    Broken,
    /// Switched to another protocol (a WebSocket); not read further.
    Upgraded,
    /// Not opened: its bytes and time only.
    Passed,
    /// The tool refused the machine's authority; its next connections pass.
    Refused,
}

/// Tokens as the provider counted them. `input` is the part not read from a
/// cache, whatever the provider's own sum includes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_read: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_write: Option<u64>,
}

/// One request in the list: what it was, without its bodies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalRow {
    pub id: u64,
    /// When the request began, in milliseconds since the Unix epoch.
    pub at_ms: u64,
    pub duration_ms: u64,
    pub tool: String,
    pub provider: String,
    pub host: String,
    #[serde(default)]
    pub method: String,
    /// With its query's secrets redacted.
    #[serde(default)]
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default)]
    pub usage: Usage,
    pub outcome: Outcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    #[serde(default)]
    pub stream: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop: Option<String>,
    /// Why a request was not read, as a code the page words: `listed` (watched,
    /// never opened), `not-trusted` (the machine does not trust the authority
    /// yet), `protocol` (no HTTP/1.1 offered), `refused` (the tool refused the
    /// authority before, or so many did there that the host passes whole),
    /// `browser` (a browser's hello: it keeps its own authorities), `private`
    /// (the host's certificate is not a public one, so it passes), `unverified`
    /// (the request that found that out), `failed` (our TLS to the host failed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub sent: u64,
    pub received: u64,
}

/// A request's or an answer's kept part: redacted headers and text.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalBody {
    pub headers: Vec<(String, String)>,
    /// Pretty JSON when the body was JSON (an assembled stream is), else its text.
    pub text: String,
    #[serde(default)]
    pub json: bool,
    /// Cut at [`BODY_KEPT`] (or at what was read).
    #[serde(default)]
    pub cut: bool,
    /// The stream's events the text was assembled from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub events: Option<u32>,
}

/// One request with its bodies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalEntry {
    pub row: JournalRow,
    #[serde(default)]
    pub request: JournalBody,
    #[serde(default)]
    pub response: JournalBody,
}

impl JournalEntry {
    /// Bytes its bodies hold, as the ring counts them.
    pub fn body_bytes(&self) -> usize {
        let headers = |b: &JournalBody| b.headers.iter().map(|(k, v)| k.len() + v.len()).sum::<usize>();
        let r = &self.row;
        self.request.text.len()
            + self.response.text.len()
            + headers(&self.request)
            + headers(&self.response)
            + r.tool.len()
            + r.provider.len()
            + r.host.len()
            + r.method.len()
            + r.path.len()
            + r.model.as_ref().map_or(0, String::len)
            + r.stop.as_ref().map_or(0, String::len)
    }

    /// The row only, its bodies let go; returns how many bytes that freed.
    pub fn drop_bodies(&mut self) -> usize {
        let before = self.body_bytes();
        self.request = JournalBody::default();
        self.response = JournalBody::default();
        before - self.body_bytes()
    }
}

/// One HTTP exchange as the network saw it, bodies decoded.
#[derive(Debug, Clone, Default)]
pub struct Seen<'a> {
    pub at_ms: u64,
    pub duration_ms: u64,
    pub host: &'a str,
    pub provider: String,
    pub method: &'a str,
    pub path: &'a str,
    pub request_headers: &'a [(String, String)],
    pub request_body: &'a [u8],
    /// None when no answer came.
    pub status: Option<u16>,
    pub response_headers: &'a [(String, String)],
    pub response_body: &'a [u8],
    /// A body read only in part (past the network's reading cap).
    pub request_cut: bool,
    pub response_cut: bool,
    pub outcome: Option<Outcome>,
    pub note: Option<&'static str>,
    pub sent: u64,
    pub received: u64,
    /// The person's own secrets and the shapes of keys, taken out of everything.
    pub redactor: Redactor,
}

/// Most of a path kept, and of a host or a method.
const PATH_MAX: usize = 2048;
const HOST_MAX: usize = 255;
const METHOD_MAX: usize = 16;

/// What `seen` was, read and redacted: the row (with `id` 0) and its bodies.
pub fn record(seen: &Seen<'_>) -> JournalEntry {
    record_with(seen, &seen.redactor)
}

/// Like [`record`], using a shared `redactor` without cloning it per entry.
pub fn record_with(seen: &Seen<'_>, r: &Redactor) -> JournalEntry {
    let header = |list: &[(String, String)], name: &str| {
        list.iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
    };
    let agent = header(seen.request_headers, "user-agent").unwrap_or_default();
    let stream = header(seen.response_headers, "content-type")
        .is_some_and(|t| t.to_ascii_lowercase().starts_with("text/event-stream"));
    let dialect = Dialect::of(seen.path);
    let read = read::read(
        dialect,
        seen.path,
        seen.request_body,
        seen.response_body,
        stream,
        r,
    );
    let outcome = seen.outcome.unwrap_or(match (seen.status, read.ended) {
        (Some(101), _) => Outcome::Upgraded,
        (Some(_), true) => Outcome::Done,
        _ => Outcome::Broken,
    });
    JournalEntry {
        row: JournalRow {
            id: 0,
            at_ms: seen.at_ms,
            duration_ms: seen.duration_ms,
            tool: tool_of(&r.text(&agent)),
            provider: read::capped(seen.provider.clone(), HOST_MAX),
            host: read::capped(seen.host.to_owned(), HOST_MAX),
            method: read::capped(seen.method.to_owned(), METHOD_MAX),
            path: read::capped(r.path(seen.path), PATH_MAX),
            model: read.model.map(|m| r.text(&m)),
            usage: read.usage,
            outcome,
            status: seen.status,
            stream,
            stop: read.stop.map(|s| r.text(&s)),
            note: seen.note.map(str::to_owned),
            sent: seen.sent,
            received: seen.received,
        },
        request: body(seen.request_headers, read.request, seen.request_cut, None, r),
        response: body(
            seen.response_headers,
            read.response,
            seen.response_cut,
            read.events,
            r,
        ),
    }
}

/// Headers kept of a message, at most.
const HEADERS_MAX: usize = 128;

fn body(
    headers: &[(String, String)],
    text: read::Text,
    cut: bool,
    events: Option<u32>,
    r: &Redactor,
) -> JournalBody {
    let (mut text, json) = match text {
        read::Text::Json(v) => (serde_json::to_string_pretty(&v).unwrap_or_default(), true),
        read::Text::Plain(t) => (t, false),
    };
    let mut cut = cut;
    if text.len() > BODY_KEPT {
        let mut end = BODY_KEPT;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        cut = true;
    }
    JournalBody {
        headers: headers
            .iter()
            .take(HEADERS_MAX)
            .map(|(k, v)| {
                (
                    read::capped(r.text(k), PATH_MAX),
                    read::capped(r.header(k, v), PATH_MAX),
                )
            })
            .collect(),
        text,
        json,
        cut,
        events,
    }
}
