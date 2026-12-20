//! `anclav doctor`: structured system health checks (hypervisor, libkrun,
//! guest image, cache/disk space, host network/proxy, secret store, browser
//! extension, `~/.ssh/config` integration), git version/hooks checks, orphan
//! secret cleanup (`--yes`), copied data directory re-scoping (`--new-scope`),
//! and going back to an older anclav on purpose (`--downgrade-data`).

use std::io::Write;

use anclav_app::{MachineRuntime, ProxyStore, SecretStore, SecretVault, ServerStore, StoreState};
use anclav_domain::{ProxyId, ServerId, VaultId};
use anclav_ssh::{HostEntries, IncludeLine};
use anclav_store_fs::Store;
use anclav_store_fs::diagnostics::{DoctorInput, DoctorReport, SecretStoreProbe, run_checks};
use anyhow::Result;
use clap::Args;
use serde_json::json;

use crate::ctx::Ctx;

#[expect(clippy::struct_excessive_bools, reason = "independent CLI flags for doctor")]
#[derive(Debug, Clone, Args)]
pub struct DoctorArgs {
    /// Remove secret store items that belong to no profile (without it, only list them).
    #[arg(long)]
    pub yes: bool,
    /// Give a copied data directory secret store items of its own.
    #[arg(long)]
    pub new_scope: bool,
    /// Emit structured JSON output instead of human-readable lines.
    #[arg(long)]
    pub json: bool,
    /// Skip live host network / proxy reachability probes.
    #[arg(long)]
    pub offline: bool,
    /// Let this copy change data a newer anclav wrote (going back to an older
    /// version on purpose): what only the newer version knows is then lost.
    #[arg(long)]
    pub downgrade_data: bool,
}

/// `--downgrade-data`: marks the data with this copy's format when written by
/// a newer anclav, returning the previous format version if downgraded.
fn downgrade_data(ctx: &Ctx) -> Result<Option<u32>> {
    Ok(anclav_store_fs::downgrade_data(ctx.layout.home())?)
}

fn write_downgrade_notice(out: &mut impl Write, downgraded_from: Option<u32>) -> Result<()> {
    match downgraded_from {
        Some(format) => writeln!(
            out,
            "WARNING: this data was written by a newer anclav (data format {format}; this copy knows up to {}). \
             This copy may change it now, and what only the newer version knows is lost: the first secret saved \
             rewrites the secrets of every profile, server and proxy at once; any settings change rewrites all \
             settings; each profile when it is next saved. Quit every newer anclav first (the app, `anclav mcp`): \
             one still running marks the data as its own again on its next change, and this copy is refused again.",
            anclav_store_fs::DATA_FORMAT
        )?,
        None => writeln!(
            out,
            "the data is in a format this copy of anclav knows: nothing changed"
        )?,
    }
    Ok(())
}

fn apply_new_scope(ctx: &mut Ctx) -> Result<usize> {
    let mut keys: Vec<VaultId> = ctx
        .profile_service()
        .list()?
        .into_iter()
        .filter_map(|p| p.vault_id)
        .collect();
    let profile_count = keys.len();
    if ctx
        .settings
        .load()
        .map_err(anyhow::Error::from_boxed)?
        .default_entry
        .has_secrets()
    {
        keys.push(VaultId::default_entry());
    }
    if SecretVault::get(&*ctx.vault, &VaultId::ip_reputation()).is_ok_and(|s| !s.is_empty()) {
        keys.push(VaultId::ip_reputation());
    }
    let server_ids: Vec<ServerId> = ctx
        .servers
        .list()
        .map_err(anyhow::Error::from_boxed)?
        .into_iter()
        .map(|s| s.id)
        .collect();
    let proxy_ids: Vec<ProxyId> = ctx
        .proxies
        .list()
        .map_err(anyhow::Error::from_boxed)?
        .into_iter()
        .map(|p| p.id)
        .collect();
    ctx.new_scope(&keys, &server_ids, &proxy_ids)?;
    Ok(profile_count)
}

/// Puts right what a crash or a killed command left half done (ADR 0036).
fn recover_interrupted(ctx: &Ctx) {
    let recovered = ctx
        .profile_service()
        .recover_interrupted(&anclav_app::RecoverWith {
            runtime: &ctx.runtime,
            disks: &ctx.disks,
            keys: &ctx.keys,
            crypt: ctx.local_crypt.as_ref(),
            snapshots: &ctx.snapshots,
        });
    for id in &recovered.removed {
        eprintln!("anclav: removed {id}, a clone cut short before its disk was copied");
    }
    for failed in &recovered.failed {
        eprintln!("anclav: not put right after an interruption: {failed}");
    }
    if let Err(e) = ctx.bundles.remove_abandoned_staging() {
        eprintln!("anclav: an interrupted import's disk stays in the data folder: {e}");
    }
}

/// Runs all doctor checks and prints human or JSON output.
/// Returns `Ok(true)` when no check failed, or `Ok(false)` when any check is `[fail]`.
pub fn run(ctx: &mut Ctx, args: &DoctorArgs) -> Result<bool> {
    run_with_writer(ctx, args, &mut std::io::stdout().lock())
}

fn run_with_writer(ctx: &mut Ctx, args: &DoctorArgs, out: &mut impl Write) -> Result<bool> {
    let downgraded_from = if args.downgrade_data {
        let from = downgrade_data(ctx)?;
        if !args.json {
            write_downgrade_notice(out, from)?;
        }
        from
    } else {
        None
    };
    ctx.prepare_secrets();
    if let Ok(pruned) = ctx.prune_expired_ephemeral() {
        for (pid, err) in &pruned.failed {
            eprintln!("anclav: expired disposable vm {pid} not pruned: {err}");
        }
    }
    recover_interrupted(ctx);
    let new_scope_copied = if args.new_scope {
        Some(apply_new_scope(ctx)?)
    } else {
        None
    };

    let git_warnings: Vec<String> = anclav_sync::hostgit::too_old()
        .into_iter()
        .map(|(git, version)| {
            format!(
                "WARNING: {} is {version}, older than 2.45.1: a repository from a machine could \
                 make it run code on a clone; update git (Xcode tools or Homebrew)",
                git.display()
            )
        })
        .collect();

    let mut git_hooks = Vec::new();
    for profile in ctx.profile_service().list()? {
        for p in &profile.projects {
            let hooks = anclav_sync::hostgit::look(&p.host_path).hooks;
            if !hooks.is_empty() {
                git_hooks.push((profile.id.to_string(), p.name.as_str().to_owned(), hooks));
            }
        }
    }

    // When only inspecting (`!args.yes`), a locked or inaccessible secret store
    // must not abort `anclav doctor` before the remaining checks run.
    let (orphan_count, orphan_err) = if args.yes {
        (Some(ctx.profile_service().orphan_secrets(true)?.len()), None)
    } else {
        match ctx.profile_service().orphan_secrets(false) {
            Ok(list) => (Some(list.len()), None),
            Err(err) => (None, Some(err.to_string())),
        }
    };
    let mut secret_probe = probe_secret_store(ctx, orphan_count, args.yes);
    if let Some(err) = orphan_err {
        if secret_probe.accessible {
            secret_probe.accessible = false;
        }
        if secret_probe.detail.is_none() {
            secret_probe.detail = Some(err);
        }
    }
    let ssh_include = ssh_include_installed(ctx);
    let report = run_checks(&DoctorInput {
        layout: &ctx.layout,
        vmm_path: ctx.vmm_path(),
        user_home: None,
        expected_guest_protocol: Some(ctx.runtime.guest_protocol()),
        ssh_include_installed: ssh_include,
        secret_store: secret_probe,
        offline: args.offline,
    });

    if args.json {
        let payload = json_payload(
            &report,
            &git_warnings,
            &git_hooks,
            orphan_count,
            args.yes,
            new_scope_copied,
            downgraded_from,
        );
        writeln!(out, "{}", serde_json::to_string_pretty(&payload)?)?;
    } else {
        write_human(
            out,
            &report,
            &git_warnings,
            &git_hooks,
            orphan_count,
            args.yes,
            new_scope_copied,
        )?;
    }
    Ok(!report.has_failures())
}

fn json_payload(
    report: &DoctorReport,
    git_warnings: &[String],
    git_hooks: &[(String, String, Vec<String>)],
    orphan_count: Option<usize>,
    removed: bool,
    new_scope_copied: Option<usize>,
    downgraded_from: Option<u32>,
) -> serde_json::Value {
    let hooks_json: Vec<_> = git_hooks
        .iter()
        .map(|(profile, project, hooks)| json!({ "profile": profile, "project": project, "hooks": hooks }))
        .collect();
    json!({
        "ok": !report.has_failures(),
        "checks": report.checks,
        "gitWarnings": git_warnings,
        "gitHooks": hooks_json,
        "orphanSecrets": orphan_count,
        "orphansRemoved": removed,
        "newScopeCopied": new_scope_copied,
        "downgradedFrom": downgraded_from,
    })
}

fn write_human(
    out: &mut impl Write,
    report: &DoctorReport,
    git_warnings: &[String],
    git_hooks: &[(String, String, Vec<String>)],
    orphan_count: Option<usize>,
    removed: bool,
    new_scope_copied: Option<usize>,
) -> Result<()> {
    if let Some(profile_count) = new_scope_copied {
        writeln!(
            out,
            "this data directory has secret store items of its own now ({profile_count} profile(s) copied)"
        )?;
    }
    for check in &report.checks {
        writeln!(out, "[{}] {}: {}", check.status.tag(), check.label, check.summary)?;
        if let Some(detail) = &check.detail {
            writeln!(out, "      {detail}")?;
        }
    }
    for warning in git_warnings {
        writeln!(out, "{warning}")?;
    }
    for (profile_id, project, hooks) in git_hooks {
        writeln!(
            out,
            "note: this computer's git runs hooks on project {project} of {profile_id} ({}): they may run \
             project files the machine changed; check what they run",
            hooks.join(", ")
        )?;
    }
    match (orphan_count, removed) {
        (None, _) => writeln!(out, "secret store could not be checked for orphan items")?,
        (Some(0), _) => writeln!(
            out,
            "no secret store item of this data directory is without a profile"
        )?,
        (Some(n), false) => {
            writeln!(
                out,
                "{n} secret store item(s) belong to no profile; `anclav doctor --yes` removes them"
            )?;
        }
        (Some(n), true) => writeln!(
            out,
            "removed {n} secret store item(s) that belonged to no profile"
        )?,
    }
    Ok(())
}

/// Probes the active secret store backend for both `doctor` and `bug-report`.
pub(crate) fn probe_secret_store(
    ctx: &Ctx,
    orphan_count: Option<usize>,
    removed_orphans: bool,
) -> SecretStoreProbe {
    match ctx.vault.current() {
        Ok(store) => {
            let backend = match &*store {
                Store::Keychain(_) => ctx.vault.local_backend_label(),
                Store::Files(_) => "file vault (test)",
                Store::OnePassword(_) => "1Password",
                Store::Bitwarden(_) => "Bitwarden",
            }
            .to_owned();
            let status = store.status();
            let (accessible, detail) = match status.state {
                StoreState::Ready => (true, None),
                StoreState::Locked => (false, Some("secret store is locked".into())),
                StoreState::NoProgram => (false, Some("secret manager CLI not installed".into())),
                StoreState::SignedOut => (false, Some("not signed in to secret manager".into())),
            };
            SecretStoreProbe {
                backend,
                accessible,
                detail,
                orphan_count,
                removed_orphans,
            }
        }
        Err(err) => SecretStoreProbe {
            backend: "secret store".into(),
            accessible: false,
            detail: Some(err.to_string()),
            orphan_count,
            removed_orphans,
        },
    }
}

/// Checks whether `~/.ssh/config` contains the valid `Include` line for this data dir.
pub(crate) fn ssh_include_installed(ctx: &Ctx) -> Option<bool> {
    let entries = HostEntries {
        path: ctx.layout.ssh_entries(),
    };
    IncludeLine::new(IncludeLine::user_config(), &entries)
        .ok()
        .and_then(|inc| inc.installed().ok())
}

#[cfg(test)]
#[path = "doctor_tests.rs"]
mod tests;
