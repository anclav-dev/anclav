//! `anclav doctor`: structured system health checks (hypervisor, libkrun,
//! guest image, cache/disk space, host network/proxy, secret store, browser
//! extension, `~/.ssh/config` integration), git version/hooks checks, orphan
//! secret cleanup (`--yes`), and copied data directory re-scoping (`--new-scope`).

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
        .unwrap_or_default()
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

/// Runs all doctor checks and prints human or JSON output.
/// Returns `Ok(true)` when no check failed, or `Ok(false)` when any check is `[fail]`.
pub fn run(ctx: &mut Ctx, args: &DoctorArgs) -> Result<bool> {
    ctx.prepare_secrets();
    if let Ok(pruned) = ctx.prune_expired_ephemeral() {
        for (pid, err) in &pruned.failed {
            eprintln!("anclav: expired disposable vm {pid} not pruned: {err}");
        }
    }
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
        print_json(
            &report,
            &git_warnings,
            &git_hooks,
            orphan_count,
            args.yes,
            new_scope_copied,
        )?;
    } else {
        print_human(
            &report,
            &git_warnings,
            &git_hooks,
            orphan_count,
            args.yes,
            new_scope_copied,
        );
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
    })
}

fn print_json(
    report: &DoctorReport,
    git_warnings: &[String],
    git_hooks: &[(String, String, Vec<String>)],
    orphan_count: Option<usize>,
    removed: bool,
    new_scope_copied: Option<usize>,
) -> Result<()> {
    let payload = json_payload(
        report,
        git_warnings,
        git_hooks,
        orphan_count,
        removed,
        new_scope_copied,
    );
    println!("{}", serde_json::to_string_pretty(&payload)?);
    Ok(())
}

fn print_human(
    report: &DoctorReport,
    git_warnings: &[String],
    git_hooks: &[(String, String, Vec<String>)],
    orphan_count: Option<usize>,
    removed: bool,
    new_scope_copied: Option<usize>,
) {
    if let Some(profile_count) = new_scope_copied {
        println!(
            "this data directory has secret store items of its own now ({profile_count} profile(s) copied)"
        );
    }
    for check in &report.checks {
        println!("[{}] {}: {}", check.status.tag(), check.label, check.summary);
        if let Some(detail) = &check.detail {
            println!("      {detail}");
        }
    }
    for warning in git_warnings {
        println!("{warning}");
    }
    for (profile_id, project, hooks) in git_hooks {
        println!(
            "note: this computer's git runs hooks on project {project} of {profile_id} ({}): they may run \
             project files the machine changed; check what they run",
            hooks.join(", ")
        );
    }
    match (orphan_count, removed) {
        (None, _) => println!("secret store could not be checked for orphan items"),
        (Some(0), _) => println!("no secret store item of this data directory is without a profile"),
        (Some(n), false) => {
            println!("{n} secret store item(s) belong to no profile; `anclav doctor --yes` removes them");
        }
        (Some(n), true) => println!("removed {n} secret store item(s) that belonged to no profile"),
    }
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
                Store::Keychain(_) => anclav_store_fs::local_vault_backend_label(),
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
mod tests {
    use super::*;

    #[test]
    fn doctor_completes_all_checks_and_returns_false_on_failures_even_when_vault_unreadable() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = Ctx::for_tests(dir.path());
        // Corrupt settings.json so vault.current() / orphan_secrets fails.
        std::fs::write(ctx.settings.path(), "{not valid json").unwrap();
        let ok = run(
            &mut ctx,
            &DoctorArgs {
                yes: false,
                new_scope: false,
                json: true,
                offline: true,
            },
        )
        .unwrap();
        assert!(
            !ok,
            "missing vmm/image and broken vault must report non-zero status"
        );
    }

    #[test]
    fn json_ok_field_matches_exit_status_even_with_advisory_warnings() {
        use anclav_store_fs::diagnostics::{CheckStatus, DoctorCheck};

        let warn_report = DoctorReport {
            checks: vec![DoctorCheck {
                id: "ssh",
                label: "SSH config",
                status: CheckStatus::Warn,
                summary: "advisory".into(),
                detail: None,
            }],
        };
        let git_warnings = vec!["WARNING: git is older than 2.45.1".to_owned()];
        let payload = json_payload(&warn_report, &git_warnings, &[], Some(0), false, None);
        assert_eq!(payload["ok"], json!(!warn_report.has_failures()));
        assert_eq!(payload["ok"], json!(true));
        assert_eq!(payload["gitWarnings"], json!(git_warnings));

        let fail_report = DoctorReport {
            checks: vec![DoctorCheck {
                id: "runtime",
                label: "Runtime",
                status: CheckStatus::Fail,
                summary: "missing".into(),
                detail: None,
            }],
        };
        let fail_payload = json_payload(&fail_report, &[], &[], Some(0), false, None);
        assert_eq!(fail_payload["ok"], json!(!fail_report.has_failures()));
        assert_eq!(fail_payload["ok"], json!(false));
    }
}
