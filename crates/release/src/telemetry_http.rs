//! Bounded HTTPS JSON POST helper for opt-in telemetry heartbeats and
//! user-submitted redacted error reports.
//!
//! Uses the shared `ureq` + `rustls` (`WebPki` roots) + host proxy configuration
//! with strict HTTPS enforcement, a 16 KiB payload ceiling, and zero redirects.

use std::time::Duration;

use ureq::Agent;

use crate::proxy::{host_tls_config, resolve_host_proxy};

/// Maximum JSON request body size accepted for telemetry or error reports (16 KiB).
pub const MAX_TELEMETRY_BODY_BYTES: usize = 16 * 1024;

/// Sends a single JSON POST over HTTPS with no redirects and a hard 16 KiB limit.
///
/// In unit tests, `http://127.0.0.1:` loopback URLs are also permitted so
/// transport behavior can be verified without external network calls.
pub fn post_telemetry_json(
    url: &str,
    json_body: &str,
    user_agent: &str,
    timeout: Duration,
) -> Result<(), String> {
    let (endpoint, https_only) = validate_endpoint(url)?;
    if json_body.len() > MAX_TELEMETRY_BODY_BYTES {
        return Err(format!(
            "telemetry payload exceeds {MAX_TELEMETRY_BODY_BYTES} bytes"
        ));
    }
    if user_agent.is_empty() || user_agent.bytes().any(|b| b.is_ascii_control()) {
        return Err("invalid user-agent header".into());
    }
    if timeout.is_zero() {
        return Err("telemetry timeout must be non-zero".into());
    }

    let proxy = resolve_host_proxy(None, https_only).map_err(|e| format!("proxy: {e}"))?;
    let agent = Agent::config_builder()
        .tls_config(host_tls_config())
        .proxy(proxy)
        .https_only(https_only)
        .max_redirects(0)
        .timeout_connect(Some(timeout))
        .timeout_global(Some(timeout))
        .build()
        .new_agent();

    let resp = agent
        .post(&endpoint)
        .header("Content-Type", "application/json")
        .header("User-Agent", user_agent)
        .send(json_body)
        .map_err(|e| format!("telemetry post failed: {e}"))?;

    let status = resp.status();
    if status.is_success() {
        Ok(())
    } else {
        Err(format!("telemetry endpoint returned HTTP {}", status.as_u16()))
    }
}

fn validate_endpoint(raw: &str) -> Result<(String, bool), String> {
    let url = raw.trim();
    if url.is_empty()
        || url
            .bytes()
            .any(|b| b.is_ascii_control() || b.is_ascii_whitespace() || b == b'\\')
    {
        return Err("malformed telemetry URL".into());
    }
    let https_only = if url.starts_with("https://") {
        true
    } else {
        #[cfg(test)]
        if url.starts_with("http://127.0.0.1:") {
            false
        } else {
            return Err("telemetry endpoint must use https://".into());
        }
        #[cfg(not(test))]
        {
            return Err("telemetry endpoint must use https://".into());
        }
    };
    let uri: ureq::http::Uri = url.parse().map_err(|_| "malformed telemetry URL".to_owned())?;
    if uri.authority().is_some_and(|a| a.as_str().contains('@')) {
        return Err("telemetry URL must not contain credentials".into());
    }
    if uri.host().is_none_or(str::is_empty) {
        return Err("telemetry URL missing host".into());
    }
    Ok((url.to_owned(), https_only))
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::thread;

    use super::*;

    fn spawn_one_shot(response: &'static str) -> (String, thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut req = String::new();
            let mut content_len = 0usize;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    req.push_str(&line);
                    break;
                }
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    content_len = v.trim().parse().unwrap_or(0);
                }
                req.push_str(&line);
            }
            let mut body = vec![0u8; content_len];
            reader.read_exact(&mut body).unwrap();
            req.push_str(&String::from_utf8_lossy(&body));
            stream.write_all(response.as_bytes()).unwrap();
            stream.flush().unwrap();
            req
        });
        (format!("http://{addr}/v1/ping"), handle)
    }

    #[test]
    fn rejects_non_https_and_oversized_payloads() {
        let err = post_telemetry_json(
            "http://telemetry.anclav.sh/v1/ping",
            "{}",
            "anclav/0.3.9",
            Duration::from_secs(2),
        )
        .unwrap_err();
        assert!(err.contains("https://"), "{err}");

        let huge = "a".repeat(MAX_TELEMETRY_BODY_BYTES + 1);
        let err = post_telemetry_json(
            "https://telemetry.anclav.sh/v1/ping",
            &huge,
            "anclav/0.3.9",
            Duration::from_secs(2),
        )
        .unwrap_err();
        assert!(err.contains("exceeds"), "{err}");
    }

    #[test]
    fn posts_json_over_loopback_and_rejects_redirects_and_5xx() {
        let (url, handle) = spawn_one_shot("HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n");
        let payload = r#"{"schema_version":1,"event":"heartbeat"}"#;
        post_telemetry_json(&url, payload, "anclav/0.3.9", Duration::from_secs(3)).unwrap();
        let req = handle.join().unwrap();
        assert!(req.starts_with("POST /v1/ping HTTP/1.1\r\n"), "{req}");
        assert!(
            req.to_ascii_lowercase()
                .contains("content-type: application/json"),
            "{req}"
        );
        assert!(
            req.to_ascii_lowercase().contains("user-agent: anclav/0.3.9"),
            "{req}"
        );
        assert!(req.ends_with(payload), "{req}");

        let (redir_url, redir_handle) = spawn_one_shot(
            "HTTP/1.1 302 Found\r\nLocation: https://telemetry.anclav.sh/other\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
        let redir_err =
            post_telemetry_json(&redir_url, "{}", "anclav/0.3.9", Duration::from_secs(3)).unwrap_err();
        assert!(redir_err.contains("302"), "{redir_err}");
        let _ = redir_handle.join();

        let (err_url, err_handle) = spawn_one_shot(
            "HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
        assert!(post_telemetry_json(&err_url, "{}", "anclav/0.3.9", Duration::from_secs(3)).is_err());
        let _ = err_handle.join();
    }
}
