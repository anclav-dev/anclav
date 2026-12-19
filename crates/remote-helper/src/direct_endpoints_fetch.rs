//! Endpoint model list fetching via `curl` with headers supplied over stdin.

use std::fmt::Write as _;
use std::io::Write;
use std::process::{Command, Stdio};

use anclav_domain::{EndpointKind, ModelId, ModelsAsk, Reach, parse_model_list_for};
use zeroize::Zeroizing;

const LIST_MAX_BYTES: &str = "4194304";
const CONNECT_TIMEOUT_S: &str = "20";
const FETCH_TIMEOUT_S: &str = "60";
const ANTHROPIC_VERSION: &str = "2023-06-01";

/// Fetches an endpoint's model list via `curl` with headers supplied strictly over
/// stdin (no API key in command arguments), matching `guest-agent/src/endpoints.rs`.
pub fn fetch_models(ask: &ModelsAsk) -> Result<Vec<ModelId>, String> {
    let e = &ask.endpoint;
    let proto = if e.url.reach() == Reach::Internet {
        "=https"
    } else {
        "=http"
    };
    let mut headers = Zeroizing::new(String::new());
    match (e.kind, &ask.key) {
        (EndpointKind::Anthropic, key) => {
            if let Some(k) = key {
                let _ = writeln!(headers, "x-api-key: {}", k.expose());
            }
            let _ = writeln!(headers, "anthropic-version: {ANTHROPIC_VERSION}");
        }
        (EndpointKind::Gemini, Some(k)) => {
            let _ = writeln!(headers, "x-goog-api-key: {}", k.expose());
        }
        (_, Some(k)) => {
            let _ = writeln!(headers, "Authorization: Bearer {}", k.expose());
        }
        (_, None) => {}
    }
    for h in &e.headers {
        let _ = writeln!(headers, "{}: {}", h.name, h.value);
    }
    let mut child = Command::new("curl")
        .args([
            "--proto",
            proto,
            "--tlsv1.2",
            "-fsS",
            "--max-filesize",
            LIST_MAX_BYTES,
        ])
        .args([
            "--connect-timeout",
            CONNECT_TIMEOUT_S,
            "--max-time",
            FETCH_TIMEOUT_S,
        ])
        .args(["-H", "@-", "--"])
        .arg(e.models_url())
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("run curl: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(headers.as_bytes())
            .map_err(|e| format!("give curl the headers: {e}"))?;
    }
    drop(headers);
    let out = child.wait_with_output().map_err(|e| format!("run curl: {e}"))?;
    if !out.status.success() {
        let said = String::from_utf8_lossy(&out.stderr);
        return Err(format!("the endpoint did not give its list: {}", said.trim()));
    }
    parse_model_list_for(e.kind, &out.stdout).map_err(|e| e.to_string())
}
