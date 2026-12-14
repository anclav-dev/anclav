//! MCP tool handlers for `network` (exits, proxy library, reachability, ports, journal).
//! Security invariant: never exposes proxy passwords or raw credentials, and never deletes data.

use anclav_app::{AppError, RuntimeStatus};
use anclav_domain::{
    Exit, ExitReach, HostOutcome, ProfileId, ProxyId, ProxyKind, SavedProxy, TorConfig, merge_ports,
};
use anyhow::{Context, Result, bail};
use serde_json::{Map, Value, json};

use crate::ctx::Ctx;

use super::protocol::{opt_limit, opt_u64, req_str, sanitize_text};

pub(crate) fn handle_network(ctx: &Ctx, args: &Map<String, Value>) -> Result<Value> {
    match req_str(args, "action")? {
        "set_exit" => network_set_exit(ctx, req_str(args, "id")?, req_str(args, "exit")?),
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

fn req_port(args: &Map<String, Value>) -> Result<u16> {
    let raw = opt_u64(args, "port")?.context("missing required parameter 'port'")?;
    let port = u16::try_from(raw).map_err(|_| anyhow::anyhow!("'port' must be 1..=65535"))?;
    if port == 0 {
        bail!("'port' must be 1..=65535");
    }
    Ok(port)
}

fn network_set_exit(ctx: &Ctx, raw_id: &str, exit_spec: &str) -> Result<Value> {
    let pid = ProfileId::try_from(raw_id)?;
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
    } else {
        bail!(
            "exit must be 'none', 'system', 'tor', or 'saved:<proxy_id>' (raw credentials are not accepted via MCP)"
        );
    };
    Ok(json!({
        "id": updated.id.as_str(),
        "exit": updated.exit.to_string(),
    }))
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
