//! MCP tool handlers for `modules` (module toggles, harnesses, projects) and
//! `system` (host status, events, templates).

use std::path::{Component as PathComponent, Path, PathBuf};

use anclav_app::{MachineRuntime, ProjectOptions, RuntimeStatus};
use anclav_domain::{
    Component, FolderGuard, Harness, Location, MachineEvent, ProfileId, ProfileTemplate, Server, ServerMode,
    TemplateExit,
};
use anyhow::{Context, Result, bail};
use rand::rng;
use serde_json::{Map, Value, json};

use crate::ctx::Ctx;
use crate::events::{format_utc_timestamp, kind_str as event_kind_str};
use crate::server_fmt::health_summary;

use super::payload::{opt_bool, opt_limit, opt_str, opt_str_vec, req_str, sanitize_text};

/// Top-level system roots (matched case-insensitively on the first path
/// component) that must never be synced into a guest machine via MCP.
const SENSITIVE_SYSTEM_ROOTS: &[&str] = &[
    "system", "library", "private", "etc", "var", "usr", "bin", "sbin", "dev", "proc", "sys", "boot", "root",
];

/// The one refusal `project_add` gives for any folder it does not take.
pub(crate) const PROJECT_PATH_REFUSED: &str = "this path cannot be added as a project over MCP: it must be an \
     existing folder inside the home folder, not a hidden folder or inside one, not apps' data (~/snap, \
     ~/Library) and not a personal folder (Desktop, Documents, Downloads, Pictures, Movies, Music); \
     the person can add other folders in the anclav app";

pub(crate) fn handle_modules(ctx: &Ctx, args: &Map<String, Value>) -> Result<Value> {
    let pid = ProfileId::try_from(req_str(args, "id")?)?;
    ctx.prepare_secrets_for_profile_id_noninteractive(&pid)?;
    match req_str(args, "action")? {
        "set_modules" => modules_set(ctx, &pid, args),
        "harnesses" => modules_harnesses(ctx, &pid),
        "harness_install" => modules_harness_install(ctx, &pid, req_str(args, "harness")?),
        "projects" => modules_projects(ctx, &pid, opt_limit(args)?),
        "project_add" => modules_project_add(ctx, &pid, args),
        other => bail!("unknown modules action: {other}"),
    }
}

pub(crate) fn handle_system(ctx: &Ctx, args: &Map<String, Value>) -> Result<Value> {
    match req_str(args, "action")? {
        "status" => system_status(ctx),
        "events" => system_events(ctx, req_str(args, "id")?, opt_limit(args)?),
        "templates" => system_templates(ctx, opt_limit(args)?),
        other => bail!("unknown system action: {other}"),
    }
}

fn modules_set(ctx: &Ctx, pid: &ProfileId, args: &Map<String, Value>) -> Result<Value> {
    let agents = opt_bool(args, "agents")?;
    let browser = opt_bool(args, "browser")?;
    let persona = opt_bool(args, "persona")?;
    let vault = opt_bool(args, "vault")?;
    if agents.is_none() && browser.is_none() && persona.is_none() && vault.is_none() {
        bail!("specify at least one of agents, browser, persona, or vault");
    }
    let svc = ctx.profile_service();
    // The device identity keeps the profile apart from this computer: an agent
    // never turns it off (the person can, in the app).
    if persona == Some(false) && svc.get(pid)?.persona_enabled {
        bail!(
            "over MCP a profile's device identity (persona) is never turned off; the person can change it in the app"
        );
    }
    if let Some(on) = agents {
        svc.set_agents_enabled(pid, on)?;
    }
    if let Some(on) = persona {
        svc.set_persona_enabled(pid, on)?;
    }
    if let Some(on) = vault {
        svc.set_vault_enabled(pid, on)?;
    }
    if let Some(on) = browser {
        // Never delete browser data via MCP (destructive actions remain human-only).
        ctx.browser().set_installed(pid, on, false)?;
    }
    let p = svc.get(pid)?;
    Ok(json!({
        "id": p.id.as_str(),
        "agents": p.agents_enabled,
        "browser": p.components.has(Component::Browser),
        "persona": p.persona_enabled,
        "vault": p.vault_enabled,
    }))
}

fn modules_harnesses(ctx: &Ctx, pid: &ProfileId) -> Result<Value> {
    let rows: Vec<Value> = ctx
        .harnesses()
        .list(pid)?
        .into_iter()
        .map(|v| {
            let mut m = Map::new();
            m.insert("id".into(), json!(v.harness.id()));
            m.insert("latest".into(), json!(v.version));
            m.insert("permission_mode".into(), json!(v.permission_mode.id()));
            if let Some(installed) = v.installed {
                m.insert("installed".into(), json!(installed));
            }
            if v.cached {
                m.insert("cached".into(), Value::Bool(true));
            }
            Value::Object(m)
        })
        .collect();
    Ok(json!({ "harnesses": rows }))
}

fn modules_harness_install(ctx: &Ctx, pid: &ProfileId, raw_harness: &str) -> Result<Value> {
    let ids: Vec<&str> = Harness::ALL.into_iter().map(Harness::id).collect();
    let harness = Harness::from_id(raw_harness)
        .with_context(|| format!("unknown harness '{raw_harness}'; one of: {}", ids.join(", ")))?;
    let done = ctx.harnesses().install(pid, harness)?;
    Ok(json!({
        "harness": harness.id(),
        "version": done.version,
        "from_cache": done.from_cache,
    }))
}

fn modules_projects(ctx: &Ctx, pid: &ProfileId, limit: usize) -> Result<Value> {
    let p = ctx.profile_service().get(pid)?;
    let total = p.projects.len();
    let status = ctx.machines().status(pid)?;
    let user = status.identity(&p).user;
    let syncs = match status {
        RuntimeStatus::Running { projects, .. } => projects,
        RuntimeStatus::Stopped { .. } => Vec::new(),
    };
    let rows: Vec<Value> = p
        .projects
        .iter()
        .take(limit)
        .map(|proj| {
            let state = syncs
                .iter()
                .find(|s| s.name == proj.name.as_str())
                .map_or("stopped", |s| s.state.as_str());
            json!({
                "name": proj.name.as_str(),
                "host_path": proj.host_path.display().to_string(),
                "guest_path": proj.guest_path(user.as_str()),
                "state": sanitize_text(state),
            })
        })
        .collect();
    let mut out = Map::new();
    out.insert("projects".into(), Value::Array(rows));
    out.insert("total".into(), json!(total));
    if total > limit {
        out.insert("truncated".into(), Value::Bool(true));
    }
    Ok(Value::Object(out))
}

pub(crate) fn validate_project_path_input(raw: &str) -> Result<PathBuf> {
    if raw.contains('\0') {
        bail!("project path must not contain NUL bytes");
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        bail!("project path must not be empty");
    }
    let path = PathBuf::from(trimmed);
    if !path.is_absolute() {
        bail!("project path must be an absolute path");
    }
    Ok(path)
}

pub(crate) fn check_allowed_project_dir(canonical: &Path, guard: &FolderGuard) -> Result<()> {
    let first = canonical.components().find_map(|c| match c {
        PathComponent::Normal(part) => part.to_str(),
        _ => None,
    });
    if first.is_some_and(|name| {
        SENSITIVE_SYSTEM_ROOTS
            .iter()
            .any(|root| name.eq_ignore_ascii_case(root))
    }) {
        bail!("refused system directory: {}", canonical.display());
    }
    guard.check_mcp(canonical)?;
    Ok(())
}

fn modules_project_add(ctx: &Ctx, pid: &ProfileId, args: &Map<String, Value>) -> Result<Value> {
    let raw_path = validate_project_path_input(req_str(args, "path")?)?;
    let guard = ctx.layout.folder_guard()?;
    // One answer for a missing path, a file and a refused folder: the agent
    // learns nothing about this computer's files from it.
    let folder = ctx
        .layout
        .project_folder(&raw_path)
        .ok()
        .filter(|folder| check_allowed_project_dir(folder, &guard).is_ok())
        .ok_or_else(|| anyhow::anyhow!(PROJECT_PATH_REFUSED))?;
    let name = opt_str(args, "name")?;
    let ignore = opt_str_vec(args, "ignore")?;
    let options = ProjectOptions {
        name,
        ignore,
        allow_private_keys: false,
        keep_git_identity: false,
        guard: &guard,
    };
    let updated = ctx
        .profile_service()
        .add_project(pid, folder, options, &mut rng())?;
    let live = ctx.machines().update_projects(pid)?;
    let added = updated
        .projects
        .last()
        .map(|p| p.name.as_str())
        .unwrap_or_default();
    Ok(json!({ "id": pid.as_str(), "name": added, "syncing_now": live }))
}

fn system_status(ctx: &Ctx) -> Result<Value> {
    let profiles = ctx.profile_service().list()?;
    let mut running = 0usize;
    let mut unreachable = 0usize;
    for p in &profiles {
        let status = ctx
            .prepare_secrets_for_profile_noninteractive(p)
            .and_then(|()| ctx.machines().status(&p.id).map_err(anyhow::Error::from));
        match status {
            Ok(RuntimeStatus::Running { .. }) => running += 1,
            Ok(RuntimeStatus::Stopped { .. }) => {}
            Err(_) => unreachable += 1,
        }
    }
    let servers = ctx.servers_service().list()?.len();
    let folders = ctx.folder_service().list()?.len();
    let proxies = ctx.proxy_library().list()?.len();
    let protocol = ctx.runtime.guest_protocol();
    let mut out = Map::new();
    out.insert("version".into(), json!(env!("CARGO_PKG_VERSION")));
    out.insert("profiles".into(), json!(profiles.len()));
    out.insert("running".into(), json!(running));
    if unreachable > 0 {
        out.insert("unreachable".into(), json!(unreachable));
    }
    if servers > 0 {
        out.insert("servers".into(), json!(servers));
    }
    if folders > 0 {
        out.insert("folders".into(), json!(folders));
    }
    if proxies > 0 {
        out.insert("proxies".into(), json!(proxies));
    }
    if let Some(img) = ctx.images.current_info().map_err(anyhow::Error::from_boxed)? {
        let mut im = Map::new();
        im.insert("id".into(), json!(img.id));
        im.insert("kernel".into(), json!(img.manifest.kernel_release));
        im.insert("size_mib".into(), json!(img.rootfs_bytes >> 20));
        if !img.fits(protocol) {
            im.insert("outdated".into(), Value::Bool(true));
        }
        if img.has_browser_layer {
            im.insert("has_browser".into(), Value::Bool(true));
        }
        out.insert("image".into(), Value::Object(im));
    }
    Ok(Value::Object(out))
}

fn system_events(ctx: &Ctx, raw_id: &str, limit: usize) -> Result<Value> {
    let pid = ProfileId::try_from(raw_id)?;
    let _ = ctx.profile_service().get(&pid)?;
    let (events, total) = ctx.events.list_with_total(&pid, limit)?;
    let rows: Vec<Value> = events.iter().map(event_row).collect();
    let mut out = Map::new();
    out.insert("events".into(), Value::Array(rows));
    out.insert("total".into(), json!(total));
    if total > limit {
        out.insert("truncated".into(), Value::Bool(true));
    }
    Ok(Value::Object(out))
}

fn event_row(ev: &MachineEvent) -> Value {
    let mut m = Map::new();
    m.insert("at".into(), json!(format_utc_timestamp(ev.at)));
    m.insert("kind".into(), json!(event_kind_str(ev.kind)));
    if ev.count > 1 {
        m.insert("count".into(), json!(ev.count));
    }
    if !ev.facts.is_empty() {
        let mut facts = Map::new();
        for (k, v) in &ev.facts {
            facts.insert(sanitize_text(k), json!(sanitize_text(v)));
        }
        m.insert("facts".into(), Value::Object(facts));
    }
    if let Some(detail) = ev.detail.as_deref().map(sanitize_text).filter(|s| !s.is_empty()) {
        m.insert("detail".into(), json!(detail));
    }
    Value::Object(m)
}

fn system_templates(ctx: &Ctx, limit: usize) -> Result<Value> {
    let all = ctx.templates().list()?;
    let total = all.len();
    let rows: Vec<Value> = all.iter().take(limit).map(template_row).collect();
    let mut out = Map::new();
    out.insert("templates".into(), Value::Array(rows));
    out.insert("total".into(), json!(total));
    if total > limit {
        out.insert("truncated".into(), Value::Bool(true));
    }
    Ok(Value::Object(out))
}

fn template_row(t: &ProfileTemplate) -> Value {
    let exit = match &t.exit {
        TemplateExit::None => "none".to_owned(),
        TemplateExit::System => "system".to_owned(),
        TemplateExit::Tor => "tor".to_owned(),
        TemplateExit::Saved { id } => format!("saved:{id}"),
    };
    let mut m = Map::new();
    m.insert("id".into(), json!(t.id.as_str()));
    m.insert("name".into(), json!(t.name.as_str()));
    m.insert("exit".into(), json!(exit));
    if let Location::Server(sid) = &t.location {
        m.insert("server".into(), json!(sid.as_str()));
    }
    if t.encrypted {
        m.insert("encrypted".into(), Value::Bool(true));
    }
    Value::Object(m)
}

pub(crate) fn handle_servers(ctx: &Ctx, args: &Map<String, Value>) -> Result<Value> {
    match req_str(args, "action")? {
        "list" => servers_list(ctx, opt_limit(args)?),
        other => bail!("unknown servers action: {other}"),
    }
}

fn servers_list(ctx: &Ctx, limit: usize) -> Result<Value> {
    let all = ctx.servers_service().list()?;
    let total = all.len();
    let rows: Vec<Value> = all.iter().take(limit).map(server_row).collect();
    let mut out = Map::new();
    out.insert("servers".into(), Value::Array(rows));
    out.insert("total".into(), json!(total));
    if total > limit {
        out.insert("truncated".into(), Value::Bool(true));
    }
    Ok(Value::Object(out))
}

fn server_row(s: &Server) -> Value {
    let mut out = Map::new();
    out.insert("id".into(), json!(s.id.as_str()));
    out.insert("name".into(), json!(s.name.as_str()));
    out.insert("host".into(), json!(s.host.as_str()));
    out.insert("port".into(), json!(s.port.get()));
    out.insert("user".into(), json!(s.user.as_str()));
    out.insert("health".into(), json!(sanitize_text(&health_summary(s))));
    out.insert("usable".into(), Value::Bool(s.usable()));
    out.insert("default_mode".into(), json!(s.default_mode()));
    out.insert(
        "supports_micro_vm".into(),
        Value::Bool(s.supports(ServerMode::MicroVm)),
    );
    out.insert(
        "supports_direct_host".into(),
        Value::Bool(s.supports(ServerMode::DirectHost)),
    );
    if s.auto_start {
        out.insert("auto_start".into(), Value::Bool(true));
    }
    Value::Object(out)
}
