//! The person's own model endpoints in the machine (ADR 0016): the harnesses'
//! system-wide files written from them (no key in them, only its variable's name),
//! and an endpoint's model list fetched through the machine's own network.

use std::fmt::Write as _;
use std::fs;
use std::io::{ErrorKind, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};

use anclav_domain::{
    Endpoint, EndpointKind, HARNESS_ROOT, ModelId, ModelsAsk, Reach, harness_configs_with,
    parse_model_list_for,
};
use anyhow::{Context, Result};

use crate::system::write_if_changed;

/// Read by every user; written by root only.
const FILE_MODE: u32 = 0o644;
const DIR_MODE: u32 = 0o755;
/// A model list larger than this is not one.
const LIST_MAX_BYTES: &str = "4194304";
const CONNECT_TIMEOUT_S: &str = "20";
const FETCH_TIMEOUT_S: &str = "60";
/// The version of the Anthropic API its model list is asked in.
const ANTHROPIC_VERSION: &str = "2023-06-01";

fn codex_installed() -> bool {
    Path::new(HARNESS_ROOT).join("codex").is_dir()
}

/// Writes the harnesses' files for `endpoints`; when Codex is installed and
/// `codex_no_telemetry` is set, also writes Codex's analytics and update opt-outs
/// into `/etc/codex/config.toml` while preserving custom endpoints. A file with
/// nothing to say goes.
pub fn apply(endpoints: &[Endpoint], codex_no_telemetry: bool) -> Result<()> {
    for f in harness_configs_with(endpoints, codex_no_telemetry && codex_installed()) {
        let path = Path::new(f.path);
        let Some(content) = f.content else {
            match fs::remove_file(path) {
                Err(e) if e.kind() != ErrorKind::NotFound => {
                    return Err(e).with_context(|| format!("remove {}", path.display()));
                }
                _ => continue,
            }
        };
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
            fs::set_permissions(dir, fs::Permissions::from_mode(DIR_MODE))?;
        }
        write_if_changed(path, &content)?;
        fs::set_permissions(path, fs::Permissions::from_mode(FILE_MODE))
            .with_context(|| format!("set the mode of {}", path.display()))?;
    }
    Ok(())
}

/// The endpoint's model ids. curl reads the key's header from its stdin, so it is
/// in no argument; a server of the internet only over https, one of this computer
/// or its network over its local route.
pub fn models(ask: &ModelsAsk) -> Result<Vec<ModelId>, String> {
    let e = &ask.endpoint;
    let proto = if e.url.reach() == Reach::Internet {
        "=https"
    } else {
        "=http"
    };
    let mut headers = String::new();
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
    let out = child.wait_with_output().map_err(|e| format!("run curl: {e}"))?;
    if !out.status.success() {
        let said = String::from_utf8_lossy(&out.stderr);
        return Err(format!("the endpoint did not give its list: {}", said.trim()));
    }
    parse_model_list_for(e.kind, &out.stdout).map_err(|e| e.to_string())
}
