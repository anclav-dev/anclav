//! `anclav proxy-lib check` and `anclav proxy-lib import`: reachability checks
//! and bounded bulk proxy import with strict secret hygiene.

use std::io::Read as _;
use std::path::Path;

use anclav_app::{AppError, BulkImportItem, CheckRoute, ProxyBatchCheck};
use anclav_domain::{ProxyId, ProxyKind, ProxyLine, SavedProxy, redact};
use anclav_reach::ThroughExit;
use anyhow::{Context, Result, bail};
use rand::rng;
use zeroize::Zeroizing;

use super::{ProxyKindArg, kind_str};
use crate::ctx::Ctx;
use crate::safe_file::open_regular_file_nofollow;

/// Maximum input size accepted by `anclav proxy-lib import` (1 MiB).
const MAX_IMPORT_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ImportSummary {
    pub imported: usize,
    pub skipped: usize,
    pub invalid: usize,
    pub truncated: usize,
}

pub(crate) fn check(ctx: &Ctx, id: Option<&str>) -> Result<()> {
    let checked = check_with(ctx, id, &ThroughExit)?;
    if checked.is_empty() {
        println!("no saved proxies");
        return Ok(());
    }
    for saved in &checked {
        println!("{}", format_check_row(saved));
    }
    Ok(())
}

pub(crate) fn check_with(
    ctx: &Ctx,
    id: Option<&str>,
    checker: &impl ProxyBatchCheck,
) -> Result<Vec<SavedProxy>> {
    let target_ids = if let Some(raw) = id {
        let pid = ProxyId::try_from(raw)?;
        let exists = ctx.proxy_library().list()?.iter().any(|p| p.id == pid);
        if !exists {
            return Err(AppError::ProxyNotFound(pid).into());
        }
        vec![pid]
    } else {
        let all = ctx.proxy_library().list()?;
        if all.is_empty() {
            return Ok(Vec::new());
        }
        all.into_iter().map(|p| p.id).collect()
    };
    ctx.prepare_secrets();
    // Through the default entry hop, or that of a profile using the proxy (ADR 0029):
    // never straight from here while any is on.
    let settings = ctx
        .settings
        .load()
        .map_err(|e| anyhow::anyhow!("read the settings: {e}"))?;
    let layout = ctx.layout.clone();
    let route = CheckRoute {
        ssh_socket: Some(std::sync::Arc::new(move |id: &anclav_domain::ProfileId| {
            layout.run(id).join(anclav_vmm_protocol::ENTRY_SSH_SOCKET)
        })),
        ..CheckRoute::by_default(settings.default_entry)
    };
    Ok(ctx
        .proxy_library()
        .check_saved(&target_ids, &route, checker, &mut |_, _| {})?)
}

pub(crate) fn format_check_row(saved: &SavedProxy) -> String {
    let status = match &saved.last_check {
        Some(c) if c.ok => match (&c.country, c.ip) {
            (Some(cc), Some(ip)) => format!("ok  {cc} ({ip})  {}ms", c.rtt_ms),
            (Some(cc), None) => format!("ok  {cc}  {}ms", c.rtt_ms),
            (None, Some(ip)) => format!("ok  {ip}  {}ms", c.rtt_ms),
            (None, None) => format!("ok  {}ms", c.rtt_ms),
        },
        Some(c) => match c.why.as_deref().map(sanitize_note).filter(|s| !s.is_empty()) {
            Some(why) => format!("failed  {why}"),
            None => "failed".to_owned(),
        },
        None => "unchecked".to_owned(),
    };
    format!(
        "{:<18} {:<6} {:<28} {status}",
        saved.id.as_str(),
        kind_str(saved.kind),
        saved.endpoint(),
    )
}

pub(crate) fn import(
    ctx: &Ctx,
    source: &str,
    default_kind: ProxyKindArg,
    replace_passwords: bool,
) -> Result<()> {
    let text = read_import_source(source)?;
    let summary = import_text(ctx, &text, default_kind.into(), replace_passwords)?;
    println!(
        "{} {}, skipped {}, invalid {}",
        if replace_passwords { "updated" } else { "imported" },
        summary.imported,
        summary.skipped,
        summary.invalid
    );
    if summary.truncated > 0 {
        println!(
            "note: skipped {} additional line(s) beyond bulk import limit",
            summary.truncated
        );
    }
    Ok(())
}

fn read_import_source(source: &str) -> Result<Zeroizing<String>> {
    if source == "-" {
        let stdin = std::io::stdin();
        return read_bounded_utf8(stdin.lock(), "stdin");
    }
    read_import_file(Path::new(source))
}

pub(crate) fn read_import_file(path: &Path) -> Result<Zeroizing<String>> {
    let (file, len) = open_regular_file_nofollow(path, "import")?;
    if len > MAX_IMPORT_BYTES as u64 {
        bail!("proxy import from {} exceeds 1 MiB limit", path.display());
    }
    read_bounded_utf8(file, &path.display().to_string())
}

fn read_bounded_utf8(reader: impl std::io::Read, label: &str) -> Result<Zeroizing<String>> {
    let mut bytes = Zeroizing::new(Vec::new());
    reader
        .take(MAX_IMPORT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .with_context(|| format!("read {label}"))?;
    if bytes.len() > MAX_IMPORT_BYTES {
        bail!("proxy import from {label} exceeds 1 MiB limit");
    }
    let raw = std::mem::take(&mut *bytes);
    match String::from_utf8(raw) {
        Ok(text) => Ok(Zeroizing::new(text)),
        Err(err) => {
            let _wiped = Zeroizing::new(err.into_bytes());
            bail!("proxy import from {label} must be valid UTF-8");
        }
    }
}

pub(crate) fn import_text(
    ctx: &Ctx,
    text: &str,
    default_kind: ProxyKind,
    replace_passwords: bool,
) -> Result<ImportSummary> {
    let parsed = ProxyLine::parse_many(text, default_kind);
    let mut items = Vec::with_capacity(parsed.entries.len());
    for entry in parsed.entries {
        if entry.parsed.user.is_some() && entry.parsed.password.is_none() {
            continue;
        }
        items.push(BulkImportItem {
            name: None,
            kind: entry.kind,
            host: entry.parsed.host,
            port: entry.parsed.port,
            user: entry.parsed.user,
            password: entry.parsed.password,
            last_check: None,
        });
    }
    if items.is_empty() {
        return Ok(ImportSummary {
            imported: 0,
            skipped: parsed.duplicates,
            invalid: parsed.invalid.len(),
            truncated: parsed.truncated,
        });
    }
    ctx.prepare_secrets();
    let count = items.len();
    let report = ctx
        .proxy_library()
        .import_list(items, replace_passwords, &mut rng())?;
    let imported = report.added.len() + report.updated.len();
    Ok(ImportSummary {
        imported,
        skipped: parsed.duplicates + count.saturating_sub(imported),
        invalid: parsed.invalid.len(),
        truncated: parsed.truncated,
    })
}

fn sanitize_note(text: &str) -> String {
    redact(text)
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}') {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .trim()
        .to_owned()
}

#[cfg(test)]
#[path = "proxy_lib_ops_tests.rs"]
mod tests;
