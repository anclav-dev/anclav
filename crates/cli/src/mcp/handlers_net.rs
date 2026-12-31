//! MCP tool handlers for `network` (exits, proxy library, reachability, ports, journal).
//! Security invariant: never exposes proxy passwords or raw credentials, and never deletes data.

use anclav_app::{AppError, ExitAsker, ExitFor, RuntimeStatus};
use anclav_domain::{
    Exit, ExitPin, ExitReach, HostOutcome, ProfileId, ProxyId, ProxyKind, ProxyNames, PublicExit,
    PublicSshExit, SavedProxy, TorConfig, merge_ports,
};
use anyhow::{Context, Result, bail};
use serde_json::{Map, Value, json};

use crate::ctx::Ctx;
use crate::exit_arg::ssh::{ForProfile, SshExitResolve, is_ssh_exit_url, resolve_ssh_exit, server_exit_key};

use super::payload::{opt_limit, opt_str, opt_u64, req_str, sanitize_text};

pub(crate) fn handle_network(ctx: &Ctx, args: &Map<String, Value>) -> Result<Value> {
    match req_str(args, "action")? {
        "set_exit" => network_set_exit(ctx, args),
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
    let mut view = json!({
        "kind": "ssh",
        "host": s.host,
        "port": s.port,
        "user": s.user,
        "fingerprint": s.fingerprint(),
        "names": names,
        "has_passphrase": s.has_passphrase,
    });
    if let Some(jump) = &s.jump {
        view["jump"] = json!({"host":jump.host,"port":jump.port,"user":jump.user,"fingerprint":jump.fingerprint(),"has_passphrase":jump.has_passphrase});
    }
    view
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

fn network_set_exit(ctx: &Ctx, args: &Map<String, Value>) -> Result<Value> {
    let pid = ProfileId::try_from(req_str(args, "id")?)?;
    let exit_spec = match opt_str(args, "exit")? {
        Some(spec) => spec,
        None if opt_str(args, "ssh_server")?.is_some() => "ssh",
        None => bail!("missing required parameter 'exit'"),
    };
    // The rule is the app's, checked under the profile's lock
    // (`ExitAsker::Agent`); a pinned profile is refused here as well before an
    // SSH exit makes a key on the person's server.
    let updated = if let Some(raw_proxy) = exit_spec.strip_prefix("saved:") {
        let proxy_id = ProxyId::try_from(raw_proxy)?;
        ctx.prepare_secrets_noninteractive()?;
        let old = ctx.snapshot_ssh_exit(&pid);
        let updated =
            ctx.profile_service()
                .set_saved_exit_as(&pid, &proxy_id, &ctx.proxies, ExitAsker::Agent)?;
        if let Some(old) = old {
            // One out of reach keeps its line until the person removes it.
            let _ = ctx.servers_service().retire_exit_key(&old, &Exit::None);
        }
        updated
    } else {
        let (exit, retired) = match exit_spec {
            "none" | "system" | "tor" => {
                let exit = match exit_spec {
                    "none" => Exit::None,
                    "system" => Exit::System,
                    _ => Exit::Tor(TorConfig::default()),
                };
                ctx.prepare_secrets_noninteractive()?;
                (exit, ctx.snapshot_ssh_exit(&pid))
            }
            spec if spec.eq_ignore_ascii_case("ssh") || is_ssh_exit_url(spec) => {
                let current = ctx.profile_service().get(&pid)?;
                if current.exit_pin != ExitPin::Off {
                    return Err(AppError::AgentExitPinned(pid).into());
                }
                // Secrets first: the exit now (its key may serve again) and the server's key.
                ctx.prepare_secrets_noninteractive()?;
                // A broken saved proxy never keeps the profile from another exit.
                let saved = ctx.snapshot_ssh_exit(&pid).unwrap_or(Exit::None);
                let exit_for = if current.location.is_local() {
                    ExitFor::ThisComputer
                } else {
                    ExitFor::Server
                };
                let for_profile = ForProfile {
                    exit_for,
                    current: &saved,
                };
                let exit = build_mcp_ssh_exit(ctx, spec, args, for_profile)?;
                (exit, Some(saved))
            }
            _ => bail!(
                "exit must be 'none', 'system', 'tor', 'saved:<proxy_id>', or 'ssh' with 'ssh_server' \
                 (raw proxy credentials are not accepted via MCP)"
            ),
        };
        let updated = ctx.profile_service().set_exit_as(&pid, &exit, ExitAsker::Agent)?;
        if let Some(old) = retired {
            // One out of reach keeps its line until the person removes it.
            let _ = ctx.servers_service().retire_exit_key(&old, &exit);
        }
        updated
    };
    let mut out = Map::new();
    out.insert("id".into(), json!(updated.id.as_str()));
    out.insert("exit".into(), json!(updated.exit.to_string()));
    if let PublicExit::Ssh(s) = &updated.exit {
        out.insert("exit_detail".into(), ssh_exit_view(s));
    }
    Ok(Value::Object(out))
}

/// Parameters that would name an SSH endpoint, key file or host key directly.
const RAW_SSH_PARAMS: &[&str] = &[
    "ssh_host",
    "ssh_user",
    "ssh_port",
    "ssh_host_key",
    "ssh_key_file",
    "ssh_passphrase_file",
];

/// Over MCP an SSH exit is only a server the person added, with the key they
/// gave it and the host key pinned when it was first reached: an agent can
/// neither have a file of this computer read as a key nor vouch for a host key.
fn build_mcp_ssh_exit(
    ctx: &Ctx,
    exit_spec: &str,
    args: &Map<String, Value>,
    for_profile: ForProfile<'_>,
) -> Result<Exit> {
    resolve_ssh_exit(Some(ctx), &mcp_ssh_exit_opts(exit_spec, args, for_profile)?)
}

/// What an agent may ask for an SSH exit (see [`build_mcp_ssh_exit`]).
pub(super) fn mcp_ssh_exit_opts<'a>(
    exit_spec: &str,
    args: &'a Map<String, Value>,
    for_profile: ForProfile<'a>,
) -> Result<SshExitResolve<'a>> {
    if is_ssh_exit_url(exit_spec) || RAW_SSH_PARAMS.iter().any(|k| args.contains_key(*k)) {
        bail!(
            "over MCP an SSH exit is a saved server only: pass 'ssh_server' and nothing else \
             (the person adds servers, or sets another SSH exit, in the app)"
        );
    }
    let ssh_server = opt_str(args, "ssh_server")?
        .context("missing required parameter 'ssh_server' (over MCP an SSH exit is a saved server)")?;
    let names = match opt_str(args, "names")? {
        None | Some("proxy") => ProxyNames::Proxy,
        Some("host") => ProxyNames::Host,
        Some(other) => bail!("'names' must be 'proxy' or 'host', got '{other}'"),
    };
    let opts = SshExitResolve {
        jump: None,
        endpoint_override: None,
        ssh_server: Some(ssh_server),
        ssh_key: None,
        ssh_passphrase_file: None,
        ssh_host_key: None,
        trust_host_key: false,
        names,
        interactive: false,
        for_profile,
        exit_key: &server_exit_key,
        probe_for: None,
    };
    Ok(opts)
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
    if !profile.location.is_local() && !profile.is_direct_host() {
        return Err(AppError::OnServer(pid).into());
    }
    ctx.prepare_secrets_for_profile_noninteractive(&profile)?;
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
    ctx.prepare_secrets_for_profile_id_noninteractive(&pid)?;
    let host_port = ctx.machines().port_open(&pid, port)?;
    Ok(json!({
        "guest_port": port,
        "host_port": host_port,
        "url": format!("http://127.0.0.1:{host_port}"),
    }))
}

fn network_port_close(ctx: &Ctx, raw_id: &str, port: u16) -> Result<Value> {
    let pid = ProfileId::try_from(raw_id)?;
    ctx.prepare_secrets_for_profile_id_noninteractive(&pid)?;
    ctx.machines().port_close(&pid, port)?;
    Ok(json!({ "guest_port": port, "closed": true }))
}

fn network_journal(ctx: &Ctx, raw_id: &str, after: u64, limit: usize) -> Result<Value> {
    let pid = ProfileId::try_from(raw_id)?;
    ctx.prepare_secrets_for_profile_id_noninteractive(&pid)?;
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
