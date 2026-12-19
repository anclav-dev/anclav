//! Secrets taken out of what the journal keeps (ADR 0025), by two rules:
//! a value under a name that says it holds a secret (a header, a JSON field, a
//! query parameter) goes whole; and any text, wherever it is (a body that is
//! not JSON, a string inside one, a header's value), loses the person's own
//! keys and what looks like a key (`sk-…`, `AIza…`, `ghp_…`, `ya29.…`, a JWT,
//! `Bearer …`, a private key block). A count of tokens (`max_tokens`) is not a
//! secret.

use serde_json::Value;

/// What a secret's value becomes.
pub const REDACTED: &str = "[redacted]";

/// Header names that carry a secret whatever their parts say.
const SECRET_HEADERS: [&str; 4] = ["authorization", "proxy-authorization", "cookie", "set-cookie"];

/// Words that make a name a secret's, as one part of it (`x-api-key`,
/// `access_token`, `client_secret`, `authorizationHeader`).
const SECRET_WORDS: [&str; 18] = [
    "key",
    "keys",
    "apikey",
    "token",
    "secret",
    "secrets",
    "password",
    "passwd",
    "session",
    "cookie",
    "cookies",
    "auth",
    "authorization",
    "credential",
    "credentials",
    "bearer",
    "jwt",
    "privatekey",
];

/// Starts of keys that are keys wherever they stand, and the least length of
/// what follows for it to be one (so `sk-` in prose stays).
const KEY_PREFIXES: [(&str, usize); 11] = [
    ("sk-ant-", 8),
    ("sk-", 16),
    ("AIza", 20),
    ("ghp_", 20),
    // GitHub OAuth / user / server-to-server / refresh tokens (Copilot CLI, gh).
    ("gho_", 20),
    ("ghu_", 20),
    ("ghs_", 20),
    ("ghr_", 20),
    ("github_pat_", 20),
    ("xai-", 20),
    // Google's OAuth access tokens.
    ("ya29.", 20),
];

/// A JWT's start (`{"` in base64url) and the least length of its header part.
const JWT_START: &str = "eyJ";
const JWT_HEADER_MIN: usize = 10;

/// The person's own secret values shorter than this are not looked for: too
/// likely to stand in ordinary text.
const OWN_MIN: usize = 8;

/// A name split into its words at `-`, `_`, `.` and lower-to-upper case changes.
fn words(name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut prev_lower = false;
    for c in name.chars() {
        if c == '-' || c == '_' || c == '.' || c == ' ' {
            out.push(std::mem::take(&mut word));
            prev_lower = false;
            continue;
        }
        if c.is_ascii_uppercase() && prev_lower {
            out.push(std::mem::take(&mut word));
        }
        prev_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
        word.push(c.to_ascii_lowercase());
    }
    out.push(word);
    out.retain(|w| !w.is_empty());
    out
}

/// Whether a header's, field's or parameter's name says its value is a secret.
pub fn is_secret_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    SECRET_HEADERS.contains(&lower.as_str()) || words(name).iter().any(|w| SECRET_WORDS.contains(&w.as_str()))
}

fn token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~' | '+' | '/' | '=')
}

/// The person's own secrets and the shapes of keys, taken out of text.
#[derive(Debug, Clone, Default)]
pub struct Redactor {
    own: Vec<String>,
}

impl Redactor {
    /// `own`: the values of the profile's keys and secret variables.
    pub fn new(own: impl IntoIterator<Item = String>) -> Self {
        let mut own: Vec<String> = own.into_iter().filter(|v| v.len() >= OWN_MIN).collect();
        // The longest first, so one that contains another goes whole.
        own.sort_by_key(|v| std::cmp::Reverse(v.len()));
        own.dedup();
        Self { own }
    }

    /// `text` without any secret it holds.
    pub fn text(&self, text: &str) -> String {
        let mut t = text.to_owned();
        for v in &self.own {
            if t.contains(v.as_str()) {
                t = t.replace(v.as_str(), REDACTED);
            }
        }
        let t = private_keys(&t);
        let t = bearer(&t);
        prefixed(&t)
    }

    /// Every secret field's value at any depth replaced whole (a list too); an
    /// object under such a name keeps its shape and loses every value in it
    /// (`{"auth": {"value": …}}`); every other string and object key loses the
    /// secrets in its text.
    pub fn json(&self, v: &mut Value) {
        match v {
            Value::Object(map) => {
                let entries = std::mem::take(map);
                for (k, mut field) in entries {
                    let secret_key = is_secret_name(&k);
                    let clean_k = self.text(&k);
                    match &mut field {
                        Value::Array(_) | Value::String(_) | Value::Number(_) if secret_key => {
                            field = Value::String(REDACTED.into());
                        }
                        Value::Object(_) if secret_key => self.all_values(&mut field),
                        _ => self.json(&mut field),
                    }
                    map.insert(clean_k, field);
                }
            }
            Value::Array(list) => list.iter_mut().for_each(|x| self.json(x)),
            Value::String(s) => {
                let clean = self.text(s);
                if clean != *s {
                    *s = clean;
                }
            }
            _ => {}
        }
    }

    /// Every string and number in `v` replaced, redacting any secret in object keys too.
    fn all_values(&self, v: &mut Value) {
        match v {
            Value::Object(map) => {
                let entries = std::mem::take(map);
                for (k, mut val) in entries {
                    let clean_k = self.text(&k);
                    self.all_values(&mut val);
                    map.insert(clean_k, val);
                }
            }
            Value::Array(list) => list.iter_mut().for_each(|x| self.all_values(x)),
            Value::String(_) | Value::Number(_) => *v = Value::String(REDACTED.into()),
            Value::Bool(_) | Value::Null => {}
        }
    }

    /// A header's value as kept.
    pub fn header(&self, name: &str, value: &str) -> String {
        if is_secret_name(name) {
            REDACTED.to_owned()
        } else {
            self.text(value)
        }
    }

    /// A path whose query's secret parameters (`?key=…`, Gemini's) and any
    /// secret in it are redacted.
    pub fn path(&self, path: &str) -> String {
        let path = match path.split_once('?') {
            None => path.to_owned(),
            Some((base, query)) => {
                let kept: Vec<String> = query
                    .split('&')
                    .map(|pair| match pair.split_once('=') {
                        Some((k, _)) if is_secret_name(k) => format!("{k}={REDACTED}"),
                        _ => pair.to_owned(),
                    })
                    .collect();
                format!("{base}?{}", kept.join("&"))
            }
        };
        self.text(&path)
    }
}

/// The length of the key of a known shape `rest` starts with, if it does.
fn key_at(rest: &str) -> Option<usize> {
    for (prefix, least) in KEY_PREFIXES {
        if let Some(tail) = rest.strip_prefix(prefix) {
            let len = tail.chars().take_while(|c| token_char(*c)).count();
            if len >= least {
                return Some(prefix.len() + len);
            }
        }
    }
    jwt_at(rest)
}

/// A JWT: three base64url parts joined by dots, the first a JSON header.
fn jwt_at(rest: &str) -> Option<usize> {
    if !rest.starts_with(JWT_START) {
        return None;
    }
    let base64url = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    let run = rest.chars().take_while(|c| base64url(*c) || *c == '.').count();
    let parts: Vec<&str> = rest[..run].split('.').collect();
    // The signature may be empty (an unsigned JWT ends at its last dot); a
    // trailing dot after a signature is punctuation, not part of the token.
    match parts.as_slice() {
        [header, payload, _] if header.len() >= JWT_HEADER_MIN && !payload.is_empty() => Some(run),
        [header, payload, sig, ""]
            if header.len() >= JWT_HEADER_MIN && !payload.is_empty() && !sig.is_empty() =>
        {
            Some(run - 1)
        }
        _ => None,
    }
}

/// Keys of the known shapes replaced where they stand.
fn prefixed(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    // A key starts a word: `task-…` holds no `sk-` key.
    let mut prev_token = false;
    while !rest.is_empty() {
        if !prev_token && let Some(len) = key_at(rest) {
            out.push_str(REDACTED);
            rest = &rest[len..];
            prev_token = true;
            continue;
        }
        let c = rest.chars().next().unwrap_or(' ');
        out.push(c);
        prev_token = c.is_ascii_alphanumeric() || c == '_' || c == '-';
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// `Bearer <token>` (any case) with its token replaced.
fn bearer(text: &str) -> String {
    const WORD: &str = "bearer ";
    let lower = text.to_ascii_lowercase();
    if !lower.contains(WORD) {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(found) = lower[at..].find(WORD) {
        let start = at + found + WORD.len();
        let len = text[start..].chars().take_while(|c| token_char(*c)).count();
        out.push_str(&text[at..start]);
        // A word after it in prose is no token: tokens are longer.
        if len >= OWN_MIN {
            out.push_str(REDACTED);
        } else {
            out.push_str(&text[start..start + len]);
        }
        at = start + len;
    }
    out.push_str(&text[at..]);
    out
}

/// `-----BEGIN … PRIVATE KEY----- … -----END … PRIVATE KEY-----` replaced; an
/// unended block goes to the end of the text.
fn private_keys(text: &str) -> String {
    const BEGIN: &str = "-----BEGIN ";
    const KEY: &str = "PRIVATE KEY-----";
    const END: &str = "-----END ";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(b) = rest.find(BEGIN) {
        let head = &rest[b..];
        let is_key = head.find('\n').map_or(head, |n| &head[..n]).contains(KEY);
        if !is_key {
            out.push_str(&rest[..b + BEGIN.len()]);
            rest = &rest[b + BEGIN.len()..];
            continue;
        }
        out.push_str(&rest[..b]);
        out.push_str(REDACTED);
        rest = match head
            .find(END)
            .and_then(|e| head[e..].find(KEY).map(|k| e + k + KEY.len()))
        {
            Some(end) => &head[end..],
            None => "",
        };
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
#[path = "redact_tests.rs"]
mod tests;
