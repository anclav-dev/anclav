//! MCP tool handlers for `network` (exits, proxy library, reachability, ports, journal).
//! Security invariant: never exposes proxy passwords or raw credentials, and never deletes data.

use std::path::PathBuf;

use anclav_app::{AppError, RuntimeStatus};
use anclav_domain::{
    DEFAULT_SSH_PORT, Exit, ExitReach, HostOutcome, ProfileId, ProxyId, ProxyKind, ProxyNames, PublicExit,
    PublicSshExit, SavedProxy, TorConfig, merge_ports, parse_ssh_exit_url, validate_ssh_host,
};
use anyhow::{Context, Result, bail};
use serde_json::{Map, Value, json};

use crate::ctx::Ctx;
use crate::exit_arg::ssh::{SshExitResolve, is_ssh_exit_url, resolve_ssh_exit};

use super::protocol::{opt_limit, opt_str, opt_u64, req_str, sanitize_text};

pub(crate) fn handle_network(ctx: &Ctx, args: &Map<String, Value>) -> Result<Value> {
    match req_str(args, "action")? {
        "set_exit" => network_set_exit(ctx, args),
        "probe_ssh_host_key" => network_probe_ssh_host_key(args),
        "list_proxies" => network_list_proxies(ctx, opt_limit(args)?),
        "check_reach" => network_check_reach(ctx, req_str(args, "id")?),
        "ports" => network_ports(ctx, req_str(args, "id")?, opt_limit(args)?),
        "port_open" => network_port_open(ctx, req_str(args, "id")?, req_port(args)?),
        "port_close" => network_port_close(ctx, req_str(args, "id")?, req_port(args)?),
        "journal" => network_journal(
            ctx,
            req_str(args, "id")?,
            opt_u64(args, "after")?.unwrap_or(0),
            opt_limit(args)?,
        ),
        other => bail!("unknown network action: {other}"),
    }
}

/// Public MCP JSON representation of [`PublicSshExit`] (never includes private key or passphrase).
pub(crate) fn ssh_exit_view(s: &PublicSshExit) -> Value {
    let names = match s.names {
        ProxyNames::Proxy => "proxy",
        ProxyNames::Host => "host",
    };
    json!({
        "kind": "ssh",
        "host": s.host,
        "port": s.port,
        "user": s.user,
        "fingerprint": s.fingerprint(),
        "names": names,
        "has_passphrase": s.has_passphrase,
    })
}

fn opt_port(args: &Map<String, Value>, key: &str) -> Result<Option<u16>> {
    let Some(raw) = opt_u64(args, key)? else {
        return Ok(None);
    };
    let port = u16::try_from(raw).map_err(|_| anyhow::anyhow!("'{key}' must be 1..=65535"))?;
    if port == 0 {
        bail!("'{key}' must be 1..=65535");
    }
    Ok(Some(port))
}

fn req_port(args: &Map<String, Value>) -> Result<u16> {
    opt_port(args, "port")?.context("missing required parameter 'port'")
}

fn network_probe_ssh_host_key(args: &Map<String, Value>) -> Result<Value> {
    let host = req_str(args, "host")?;
    validate_ssh_host(host)?;
    let port = opt_port(args, "port")?.unwrap_or(DEFAULT_SSH_PORT);
    let probed = anclav_net::probe_ssh_host_key(host, port)?;
    Ok(json!({
        "key_type": probed.key_type,
        "host_key": probed.host_key,
        "fingerprint": probed.fingerprint,
    }))
}

fn network_set_exit(ctx: &Ctx, args: &Map<String, Value>) -> Result<Value> {
    let pid = ProfileId::try_from(req_str(args, "id")?)?;
    let exit_spec = match opt_str(args, "exit")? {
        Some(spec) => spec,
        None if opt_str(args, "ssh_server")?.is_some() => "ssh",
        None => bail!("missing required parameter 'exit'"),
    };
    let updated = if exit_spec == "none" {
        ctx.prepare_secrets_noninteractive()?;
        ctx.profile_service().set_exit(&pid, &Exit::None)?
    } else if exit_spec == "system" {
        ctx.prepare_secrets_noninteractive()?;
        ctx.profile_service().set_exit(&pid, &Exit::System)?
    } else if exit_spec == "tor" {
        ctx.prepare_secrets_noninteractive()?;
        ctx.profile_service()
            .set_exit(&pid, &Exit::Tor(TorConfig::default()))?
    } else if let Some(raw_proxy) = exit_spec.strip_prefix("saved:") {
        let proxy_id = ProxyId::try_from(raw_proxy)?;
        ctx.prepare_secrets_noninteractive()?;
        ctx.profile_service()
            .set_saved_exit(&pid, &proxy_id, &ctx.proxies)?
    } else if exit_spec.eq_ignore_ascii_case("ssh") || is_ssh_exit_url(exit_spec) {
        let exit = build_mcp_ssh_exit(ctx, exit_spec, args)?;
        ctx.prepare_secrets_noninteractive()?;
        ctx.profile_service().set_exit(&pid, &exit)?
    } else {
        bail!(
            "exit must be 'none', 'system', 'tor', 'saved:<proxy_id>', 'ssh', or 'ssh://user@host[:port]' \
             (raw proxy credentials are not accepted via MCP)"
        );
    };
    let mut out = Map::new();
    out.insert("id".into(), json!(updated.id.as_str()));
    out.insert("exit".into(), json!(updated.exit.to_string()));
    if let PublicExit::Ssh(s) = &updated.exit {
        out.insert("exit_detail".into(), ssh_exit_view(s));
    }
    Ok(Value::Object(out))
}

fn build_mcp_ssh_exit(ctx: &Ctx, exit_spec: &str, args: &Map<String, Value>) -> Result<Exit> {
    let ssh_server = opt_str(args, "ssh_server")?;
    let ssh_host = opt_str(args, "ssh_host")?;
    let ssh_user = opt_str(args, "ssh_user")?;
    let ssh_port = opt_port(args, "ssh_port")?;
    let ssh_host_key = opt_str(args, "ssh_host_key")?;
    let ssh_key_file = opt_str(args, "ssh_key_file")?
        .map(validate_mcp_file_path)
        .transpose()?;
    let ssh_passphrase_file = opt_str(args, "ssh_passphrase_file")?
        .map(validate_mcp_file_path)
        .transpose()?;
    let names = match opt_str(args, "names")? {
        None | Some("proxy") => ProxyNames::Proxy,
        Some("host") => ProxyNames::Host,
        Some(other) => bail!("'names' must be 'proxy' or 'host', got '{other}'"),
    };
    // A saved server's key only ever goes to that server's own endpoint and
    // pinned host key: an agent cannot point it at another host.
    if ssh_server.is_some()
        && (is_ssh_exit_url(exit_spec)
            || ssh_host.is_some()
            || ssh_user.is_some()
            || ssh_port.is_some()
            || ssh_host_key.is_some()
            || ssh_key_file.is_some()
            || ssh_passphrase_file.is_some())
    {
        bail!(
            "ssh_server uses the saved server's own endpoint, host key, and key: \
             do not combine it with an ssh:// URL, ssh_host, ssh_user, ssh_port, ssh_host_key, \
             ssh_key_file, or ssh_passphrase_file"
        );
    }
    let endpoint_override = if is_ssh_exit_url(exit_spec) {
        if ssh_host.is_some() || ssh_user.is_some() || ssh_port.is_some() {
            bail!("do not combine an ssh:// URL with ssh_host, ssh_user, or ssh_port");
        }
        Some(parse_ssh_exit_url(exit_spec)?)
    } else if ssh_server.is_some() {
        None
    } else {
        let host = ssh_host.context("missing required parameter 'ssh_host'")?;
        let user = ssh_user.context("missing required parameter 'ssh_user'")?;
        let port = ssh_port.unwrap_or(DEFAULT_SSH_PORT);
        Some((user.to_owned(), host.to_owned(), port))
    };
    let opts = SshExitResolve {
        endpoint_override,
        ssh_server,
        ssh_key: ssh_key_file.as_deref(),
        ssh_passphrase_file: ssh_passphrase_file.as_deref(),
        ssh_host_key,
        trust_host_key: false,
        names,
        interactive: false,
        home_override: None,
    };
    resolve_ssh_exit(Some(ctx), &opts)
}

fn validate_mcp_file_path(raw: &str) -> Result<PathBuf> {
    if raw.is_empty() || raw.chars().any(char::is_control) {
        bail!("file path must not be empty or contain control characters");
    }
    let path = PathBuf::from(raw);
    if !path.is_absolute() {
        bail!("file path must be an absolute host path");
    }
    Ok(path)
}

fn network_list_proxies(ctx: &Ctx, limit: usize) -> Result<Value> {
    let all = ctx.proxy_library().list()?;
    let total = all.len();
    let rows: Vec<Value> = all.iter().take(limit).map(proxy_row).collect();
    let mut out = Map::new();
    out.insert("proxies".into(), Value::Array(rows));
    out.insert("total".into(), json!(total));
    if total > limit {
        out.insert("truncated".into(), Value::Bool(true));
    }
    Ok(Value::Object(out))
}

fn proxy_row(p: &SavedProxy) -> Value {
    let scheme = match p.kind {
        ProxyKind::Http => "http",
        ProxyKind::Socks5 => "socks5",
    };
    let mut out = Map::new();
    out.insert("id".into(), json!(p.id.as_str()));
    if let Some(label) = &p.name {
        out.insert("label".into(), json!(label));
    }
    out.insert("scheme".into(), json!(scheme));
    out.insert("host".into(), json!(p.proxy.host));
    out.insert("port".into(), json!(p.proxy.port));
    if let Some(check) = &p.last_check
        && let Some(country) = &check.country
    {
        out.insert("country".into(), json!(country));
    }
    Value::Object(out)
}

fn network_check_reach(ctx: &Ctx, raw_id: &str) -> Result<Value> {
    let pid = ProfileId::try_from(raw_id)?;
    ctx.prepare_secrets_noninteractive()?;
    let report = ctx.check_reach(&pid)?;
    let out = match report {
        ExitReach::NoExit => json!({ "status": "no_exit" }),
        ExitReach::Tunnel => json!({ "status": "tunnel" }),
        ExitReach::Tor => json!({ "status": "tor" }),
        ExitReach::Elsewhere => json!({ "status": "remote_server" }),
        ExitReach::Checked(hosts) => {
            let rows: Vec<Value> = hosts
                .iter()
                .map(|h| {
                    let mut m = Map::new();
                    m.insert(
                        "host".into(),
                        json!(format!("{}:{}", h.needed.host, h.needed.port)),
                    );
                    let status = match h.reached.outcome {
                        HostOutcome::Open => "ok",
                        other => other.code(),
                    };
                    m.insert("status".into(), json!(status));
                    if let Some(why) = h
                        .reached
                        .why
                        .as_deref()
                        .map(sanitize_text)
                        .filter(|s| !s.is_empty())
                    {
                        m.insert("why".into(), json!(why));
                    }
                    Value::Object(m)
                })
                .collect();
            json!({ "status": "checked", "hosts": rows })
        }
    };
    Ok(out)
}

fn network_ports(ctx: &Ctx, raw_id: &str, limit: usize) -> Result<Value> {
    let pid = ProfileId::try_from(raw_id)?;
    let profile = ctx.profile_service().get(&pid)?;
    if !profile.location.is_local() {
        return Err(AppError::OnServer(pid).into());
    }
    let status = ctx.machines().status(&pid)?;
    let live = match &status {
        RuntimeStatus::Running { ports, .. } => ports.as_slice(),
        RuntimeStatus::Stopped { .. } => &[],
    };
    let merged = merge_ports(live, &profile.pinned_ports);
    let total = merged.len();
    let rows: Vec<Value> = merged
        .into_iter()
        .take(limit)
        .map(|r| {
            let mut m = Map::new();
            m.insert("guest_port".into(), json!(r.guest_port));
            if !r.process.is_empty() {
                m.insert("process".into(), json!(sanitize_text(&r.process)));
            }
            if let Some(hp) = r.host_port {
                m.insert("host_port".into(), json!(hp));
            }
            if r.pinned {
                m.insert("pinned".into(), Value::Bool(true));
            }
            Value::Object(m)
        })
        .collect();
    let mut out = Map::new();
    out.insert("ports".into(), Value::Array(rows));
    out.insert("total".into(), json!(total));
    if total > limit {
        out.insert("truncated".into(), Value::Bool(true));
    }
    Ok(Value::Object(out))
}

fn network_port_open(ctx: &Ctx, raw_id: &str, port: u16) -> Result<Value> {
    let pid = ProfileId::try_from(raw_id)?;
    let host_port = ctx.machines().port_open(&pid, port)?;
    Ok(json!({
        "guest_port": port,
        "host_port": host_port,
        "url": format!("http://127.0.0.1:{host_port}"),
    }))
}

fn network_port_close(ctx: &Ctx, raw_id: &str, port: u16) -> Result<Value> {
    let pid = ProfileId::try_from(raw_id)?;
    ctx.machines().port_close(&pid, port)?;
    Ok(json!({ "guest_port": port, "closed": true }))
}

fn network_journal(ctx: &Ctx, raw_id: &str, after: u64, limit: usize) -> Result<Value> {
    let pid = ProfileId::try_from(raw_id)?;
    let view = ctx.journal().page(&pid, after)?;
    let total = view.page.rows.len();
    let rows: Vec<Value> = view
        .page
        .rows
        .into_iter()
        .rev()
        .take(limit)
        .map(|r| {
            let mut m = Map::new();
            m.insert("id".into(), json!(r.id));
            m.insert("tool".into(), json!(sanitize_text(&r.tool)));
            m.insert("provider".into(), json!(sanitize_text(&r.provider)));
            if let Some(model) = r.model {
                m.insert("model".into(), json!(sanitize_text(&model)));
            }
            m.insert("method".into(), json!(sanitize_text(&r.method)));
            m.insert("path".into(), json!(sanitize_text(&r.path)));
            m.insert("duration_ms".into(), json!(r.duration_ms));
            m.insert("outcome".into(), json!(format!("{:?}", r.outcome)));
            if let Some(code) = r.status {
                m.insert("status".into(), json!(code));
            }
            if let Some(v) = r.usage.input {
                m.insert("in".into(), json!(v));
            }
            if let Some(v) = r.usage.output {
                m.insert("out".into(), json!(v));
            }
            Value::Object(m)
        })
        .collect();
    let mut out = Map::new();
    out.insert("entries".into(), Value::Array(rows));
    out.insert("total".into(), json!(total));
    if total > limit {
        out.insert("truncated".into(), Value::Bool(true));
    }
    Ok(Value::Object(out))
}
