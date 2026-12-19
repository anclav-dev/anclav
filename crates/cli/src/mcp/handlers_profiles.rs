//! MCP tool handlers for `profiles`, `folders`, and `servers`.

use std::collections::HashMap;

use anclav_app::{NewProfileOptions, RuntimeStatus, StartOutcome};
use anclav_domain::{
    Component, FOLDER_COLOR_MIN, FolderId, Location, Profile, ProfileFolder, ProfileId, ServerHealth,
    ServerId, ServerMode, UserName,
};
use anyhow::{Result, bail};
use rand::rng;
use serde_json::{Map, Value, json};

use crate::ctx::Ctx;

use super::payload::{opt_bool, opt_limit, opt_str, opt_u64, req_str, sanitize_text};

pub(crate) fn handle_profiles(ctx: &Ctx, args: &Map<String, Value>) -> Result<Value> {
    match req_str(args, "action")? {
        "list" => profiles_list(ctx, opt_limit(args)?),
        "show" => profiles_show(ctx, req_str(args, "id")?),
        "create" => profiles_create(ctx, args),
        "start" => profiles_start(ctx, req_str(args, "id")?),
        "stop" => profiles_stop(ctx, req_str(args, "id")?),
        "rename" => profiles_rename(ctx, req_str(args, "id")?, req_str(args, "name")?),
        "set_resources" => profiles_set_resources(ctx, args),
        other => bail!("unknown profiles action: {other}"),
    }
}

pub(crate) fn handle_folders(ctx: &Ctx, args: &Map<String, Value>) -> Result<Value> {
    match req_str(args, "action")? {
        "list" => folders_list(ctx, opt_limit(args)?),
        "create" => folders_create(ctx, args),
        "assign" => folders_assign(ctx, args),
        "rename" => folders_rename(ctx, args),
        other => bail!("unknown folders action: {other}"),
    }
}

fn profiles_list(ctx: &Ctx, limit: usize) -> Result<Value> {
    let all = ctx.profile_service().list()?;
    let total = all.len();
    let mut rows = Vec::with_capacity(total.min(limit));
    for p in all.into_iter().take(limit) {
        let status = ctx
            .prepare_secrets_for_profile_noninteractive(&p)
            .and_then(|()| ctx.machines().status(&p.id).map_err(anyhow::Error::from));
        rows.push(match status {
            Ok(st) => profile_summary(&p, Some(&st), None),
            Err(err) => profile_summary(&p, None, Some(&err.to_string())),
        });
    }
    let mut out = Map::new();
    out.insert("profiles".into(), Value::Array(rows));
    out.insert("total".into(), json!(total));
    if total > limit {
        out.insert("truncated".into(), Value::Bool(true));
    }
    Ok(Value::Object(out))
}

fn profiles_show(ctx: &Ctx, raw_id: &str) -> Result<Value> {
    let pid = ProfileId::try_from(raw_id)?;
    let p = ctx.profile_service().get(&pid)?;
    ctx.prepare_secrets_for_profile_noninteractive(&p)?;
    let status = ctx.machines().status(&pid)?;
    Ok(profile_detail(&p, &status))
}

fn profiles_create(ctx: &Ctx, args: &Map<String, Value>) -> Result<Value> {
    let name = req_str(args, "name")?;
    let encrypted = opt_bool(args, "encrypted")?.unwrap_or(false);
    let folder_id = opt_str(args, "folder")?.map(FolderId::try_from).transpose()?;
    let req_mode = match opt_str(args, "mode")? {
        None => None,
        Some("vm") => Some(ServerMode::MicroVm),
        Some("direct") => Some(ServerMode::DirectHost),
        Some(other) => bail!("invalid mode: {other}"),
    };
    if encrypted && matches!(req_mode, Some(ServerMode::DirectHost)) {
        return Err(anclav_app::AppError::DirectHostUnsupported {
            feature: "disk encryption",
        }
        .into());
    }
    let (location, runtime_mode, server_free_bytes, server_user) = match opt_str(args, "server")? {
        Some(raw_sid) => {
            let sid = ServerId::try_from(raw_sid)?;
            let (place, mode) = if encrypted {
                (ctx.servers_service().place_encrypted(&sid)?, ServerMode::MicroVm)
            } else {
                ctx.servers_service().place_with_mode(&sid, req_mode)?
            };
            let srv = ctx.servers_service().get(&sid).ok();
            let free = srv.as_ref().and_then(|s| match &s.health {
                ServerHealth::Checked { facts } => facts.free_bytes,
                _ => None,
            });
            let user = srv.and_then(|s| UserName::direct_host_login(s.user.as_str()).ok());
            (place, mode, free, user)
        }
        None => (Location::Local, ServerMode::MicroVm, None, None),
    };
    if encrypted || !location.is_local() {
        ctx.prepare_secrets_noninteractive()?;
    }
    let options = NewProfileOptions {
        agents_enabled: opt_bool(args, "agents")?.unwrap_or(true),
        vault_enabled: opt_bool(args, "vault")?.unwrap_or(false),
        runtime_mode,
        ..NewProfileOptions::default()
    };
    let svc = ctx.profile_service();
    let mut device = svc.draw(&mut rng());
    if runtime_mode.is_direct_host()
        && let Some(user) = server_user
    {
        device.user = user;
    }
    let resources = if location.is_local() {
        svc.new_resources()
    } else {
        svc.new_resources_for_server(server_free_bytes)
    };
    let created = ctx
        .folder_service()
        .with_verified_folder(folder_id.as_ref(), |fid| match (encrypted, &location) {
            (true, Location::Local) => svc.create_local_encrypted_with_options(
                name,
                device,
                resources,
                fid,
                options,
                ctx.local_crypt.as_ref(),
            ),
            (true, Location::Server(_)) => svc.create_encrypted_on_server_with_options(
                name,
                device,
                resources,
                location,
                fid,
                options,
                &ctx.servers,
            ),
            (false, _) => svc.create_in_folder_with_options(name, device, resources, location, fid, options),
        })?;
    ctx.refresh_ssh_config_if_enabled();
    let status = ctx.machines().status(&created.id)?;
    Ok(profile_detail(&created, &status))
}

fn profiles_start(ctx: &Ctx, raw_id: &str) -> Result<Value> {
    let pid = ProfileId::try_from(raw_id)?;
    match ctx.start_noninteractive(&pid)? {
        StartOutcome::AlreadyRunning { changed } => Ok(json!({
            "id": pid.as_str(),
            "state": "already_running",
            "restart_needed": changed.any(),
        })),
        StartOutcome::Started {
            provisioned,
            provision_s,
            boot_s,
        } => {
            let mut out = Map::new();
            out.insert("id".into(), json!(pid.as_str()));
            out.insert("state".into(), json!("running"));
            if provisioned {
                out.insert("provision_s".into(), json!((provision_s * 100.0).round() / 100.0));
            }
            out.insert("boot_s".into(), json!((boot_s * 100.0).round() / 100.0));
            Ok(Value::Object(out))
        }
    }
}

fn profiles_stop(ctx: &Ctx, raw_id: &str) -> Result<Value> {
    let pid = ProfileId::try_from(raw_id)?;
    let profile = ctx.profile_service().get(&pid)?;
    ctx.prepare_secrets_for_profile_noninteractive(&profile)?;
    ctx.stop(&pid)?;
    Ok(json!({ "id": pid.as_str(), "state": "stopped" }))
}

fn profiles_rename(ctx: &Ctx, raw_id: &str, name: &str) -> Result<Value> {
    let pid = ProfileId::try_from(raw_id)?;
    let updated = ctx.profile_service().rename(&pid, name)?;
    ctx.refresh_ssh_config_if_enabled();
    Ok(json!({ "id": updated.id.as_str(), "name": updated.name }))
}

fn profiles_set_resources(ctx: &Ctx, args: &Map<String, Value>) -> Result<Value> {
    let pid = ProfileId::try_from(req_str(args, "id")?)?;
    let svc = ctx.profile_service();
    let profile = svc.get(&pid)?;
    let cores = opt_u64(args, "cores")?;
    let memory = opt_u64(args, "memory_mib")?;
    let disk = opt_u64(args, "disk_mib")?;
    if cores.is_none() && memory.is_none() && disk.is_none() {
        bail!("specify at least one of cores, memory_mib, or disk_mib");
    }
    let mut r = profile.resources;
    if let Some(c) = cores {
        r.cores = u8::try_from(c).map_err(|_| anyhow::anyhow!("'cores' out of range"))?;
    }
    if let Some(m) = memory {
        r.memory_mib = u32::try_from(m).map_err(|_| anyhow::anyhow!("'memory_mib' out of range"))?;
    }
    if let Some(d) = disk {
        r.disk_mib = u32::try_from(d).map_err(|_| anyhow::anyhow!("'disk_mib' out of range"))?;
    }
    let updated = svc.update_resources(&pid, r)?;
    let warnings: Vec<String> = svc
        .resource_warnings(&updated.resources)
        .into_iter()
        .map(|w| sanitize_text(&w.to_string()))
        .collect();
    let mut out = Map::new();
    out.insert("id".into(), json!(updated.id.as_str()));
    out.insert("cores".into(), json!(updated.resources.cores));
    out.insert("memory_mib".into(), json!(updated.resources.memory_mib));
    out.insert("disk_mib".into(), json!(updated.resources.disk_mib));
    if !warnings.is_empty() {
        out.insert("warnings".into(), json!(warnings));
    }
    Ok(Value::Object(out))
}

fn profile_summary(p: &Profile, status: Option<&RuntimeStatus>, status_err: Option<&str>) -> Value {
    let mut out = Map::new();
    out.insert("id".into(), json!(p.id.as_str()));
    out.insert("name".into(), json!(p.name));
    out.insert("ssh_alias".into(), json!(format!("anclav-{}", p.id.as_str())));
    out.insert("state".into(), json!(status.map_or("unreachable", state_str)));
    if let Some(err) = status_err {
        out.insert("status_error".into(), json!(sanitize_text(err)));
    }
    out.insert("exit".into(), json!(p.exit.to_string()));
    if let anclav_domain::PublicExit::Ssh(s) = &p.exit {
        out.insert("exit_detail".into(), super::handlers_net::ssh_exit_view(s));
    }
    if let Location::Server(sid) = &p.location {
        out.insert("server".into(), json!(sid.as_str()));
    }
    if p.is_direct_host() {
        out.insert("runtime_mode".into(), json!(p.runtime_mode));
    }
    if let Some(fid) = &p.folder {
        out.insert("folder".into(), json!(fid.as_str()));
    }
    if p.encrypted {
        out.insert("encrypted".into(), Value::Bool(true));
    }
    Value::Object(out)
}

fn profile_detail(p: &Profile, status: &RuntimeStatus) -> Value {
    let mut out = Map::new();
    out.insert("id".into(), json!(p.id.as_str()));
    out.insert("name".into(), json!(p.name));
    out.insert("ssh_alias".into(), json!(format!("anclav-{}", p.id.as_str())));
    out.insert("state".into(), json!(state_str(status)));
    out.insert("exit".into(), json!(p.exit.to_string()));
    if let anclav_domain::PublicExit::Ssh(s) = &p.exit {
        out.insert("exit_detail".into(), super::handlers_net::ssh_exit_view(s));
    }
    if let Location::Server(sid) = &p.location {
        out.insert("server".into(), json!(sid.as_str()));
    }
    if p.is_direct_host() {
        out.insert("runtime_mode".into(), json!(p.runtime_mode));
    }
    if let Some(fid) = &p.folder {
        out.insert("folder".into(), json!(fid.as_str()));
    }
    if p.encrypted {
        out.insert("encrypted".into(), Value::Bool(true));
    }
    out.insert(
        "resources".into(),
        json!({
            "cores": p.resources.cores,
            "memory_mib": p.resources.memory_mib,
            "disk_mib": p.resources.disk_mib,
        }),
    );
    out.insert(
        "modules".into(),
        json!({
            "agents": p.agents_enabled,
            "browser": p.components.has(Component::Browser),
            "persona": p.persona_enabled,
            "vault": p.vault_enabled,
        }),
    );
    out.insert(
        "device".into(),
        json!({
            "hostname": p.device.hostname.as_str(),
            "user": p.device.user.as_str(),
            "timezone": p.device.timezone.as_str(),
            "locale": p.device.locale.as_str(),
        }),
    );
    if !p.harnesses.is_empty() {
        let harnesses: Vec<&str> = p.harnesses.keys().map(|h| h.id()).collect();
        out.insert("harnesses".into(), json!(harnesses));
    }
    if !p.projects.is_empty() {
        let projects: Vec<&str> = p.projects.iter().map(|proj| proj.name.as_str()).collect();
        out.insert("projects".into(), json!(projects));
    }
    Value::Object(out)
}

const fn state_str(status: &RuntimeStatus) -> &'static str {
    match status {
        RuntimeStatus::Running { .. } => "running",
        RuntimeStatus::Stopped { .. } => "stopped",
    }
}

fn folders_list(ctx: &Ctx, limit: usize) -> Result<Value> {
    let folders = ctx.folder_service().list()?;
    let total = folders.len();
    let mut counts: HashMap<FolderId, usize> = HashMap::new();
    for p in ctx.profile_service().list()? {
        if let Some(fid) = p.folder {
            *counts.entry(fid).or_default() += 1;
        }
    }
    let rows: Vec<Value> = folders
        .iter()
        .take(limit)
        .map(|f| folder_row(f, counts.get(&f.id).copied().unwrap_or(0)))
        .collect();
    let mut out = Map::new();
    out.insert("folders".into(), Value::Array(rows));
    out.insert("total".into(), json!(total));
    if total > limit {
        out.insert("truncated".into(), Value::Bool(true));
    }
    Ok(Value::Object(out))
}

fn folders_create(ctx: &Ctx, args: &Map<String, Value>) -> Result<Value> {
    let name = req_str(args, "name")?;
    let color = match opt_u64(args, "color")? {
        Some(c) => u8::try_from(c).map_err(|_| anyhow::anyhow!("'color' must be 1..=8"))?,
        None => FOLDER_COLOR_MIN,
    };
    let created = ctx.folder_service().create(name, color, &mut rng())?;
    Ok(folder_row(&created, 0))
}

fn folders_rename(ctx: &Ctx, args: &Map<String, Value>) -> Result<Value> {
    let fid = FolderId::try_from(req_str(args, "id")?)?;
    let name = req_str(args, "name")?;
    let color = opt_u64(args, "color")?
        .map(|c| u8::try_from(c).map_err(|_| anyhow::anyhow!("'color' must be 1..=8")))
        .transpose()?;
    let updated = ctx.folder_service().rename_opt(&fid, name, color)?;
    Ok(json!({
        "id": updated.id.as_str(),
        "name": updated.name.as_str(),
        "color": updated.color,
    }))
}

fn folders_assign(ctx: &Ctx, args: &Map<String, Value>) -> Result<Value> {
    let pid = ProfileId::try_from(req_str(args, "profile_id")?)?;
    let target = opt_str(args, "id")?.map(FolderId::try_from).transpose()?;
    ctx.folder_service().assign_profile(&pid, target.as_ref())?;
    let mut out = Map::new();
    out.insert("profile_id".into(), json!(pid.as_str()));
    if let Some(fid) = target {
        out.insert("folder_id".into(), json!(fid.as_str()));
    }
    Ok(Value::Object(out))
}

fn folder_row(f: &ProfileFolder, count: usize) -> Value {
    json!({
        "id": f.id.as_str(),
        "name": f.name.as_str(),
        "color": f.color,
        "profiles": count,
    })
}
