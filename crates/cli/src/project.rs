//! `anclav project`: host folders kept in sync with `~/work/<name>` in a machine.

use std::path::PathBuf;

use anclav_app::{ProjectOptions, ProjectSync, RuntimeStatus};
use anclav_domain::{Profile, ProfileId, shown};
use anclav_store_fs::Layout;
use anyhow::{Context, Result};
use clap::Subcommand;
use rand::rng;

use crate::ctx::Ctx;

mod review;

#[derive(Debug, Subcommand)]
pub enum ProjectCmd {
    /// Keep a host folder in sync with ~/work/<name> in the profile's machine (while
    /// it runs).
    Add {
        id: String,
        folder: PathBuf,
        /// The folder's name in the machine (default: the host folder's name).
        #[arg(long = "as")]
        name: Option<String>,
        /// Also skip names like this (`name`, `*.ext`, `prefix*`); may repeat.
        #[arg(long)]
        ignore: Vec<String>,
        /// Copy files holding a private key into the machine too (they stay on
        /// this computer by default).
        #[arg(long)]
        allow_private_keys: bool,
        /// Give the machine the repository's `[user]` (your name and email); without
        /// it the machine's agents commit as the machine's own identity.
        #[arg(long)]
        keep_git_identity: bool,
    },
    /// Show how the machine's version of a file waiting for review differs from
    /// this computer's, with the hash `accept` takes.
    Diff { id: String, name: String, path: String },
    /// Apply the machine's version of a file waiting for review (hooks, editor and
    /// agent settings, `.gitmodules` …): only the version with this hash, the one
    /// `diff` showed.
    Accept {
        id: String,
        name: String,
        path: String,
        hash: String,
    },
    /// Stop syncing a project; both folders stay as they are.
    Rm { id: String, name: String },
    /// A profile's projects and how their sync stands.
    List { id: String },
}

/// Files at the top of a project that commonly hold tokens or passwords.
fn token_files(folder: &std::path::Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut found: Vec<String> = entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| {
            n.starts_with(".env")
                || matches!(
                    n.as_str(),
                    ".npmrc" | ".pypirc" | ".netrc" | "credentials.json" | ".dockercfg"
                )
        })
        .collect();
    found.sort();
    found
}

fn id(s: &str) -> Result<ProfileId> {
    ProfileId::try_from(s).map_err(Into::into)
}

/// `name state, name state` for `anclav list`.
pub fn summary(states: &[ProjectSync]) -> String {
    states
        .iter()
        .map(|p| format!("{} {}", p.name, shown(&p.state)))
        .collect::<Vec<_>>()
        .join("; ")
}

fn list(ctx: &Ctx, profile: &Profile) -> Result<()> {
    ctx.prepare_secrets_for_profile(profile);
    let status = ctx.machines().status(&profile.id)?;
    // A running machine keeps the user it booted with until it restarts.
    let user = status.identity(profile).user;
    let syncs = match status {
        RuntimeStatus::Running { projects, .. } => projects,
        RuntimeStatus::Stopped { .. } => vec![],
    };
    if profile.projects.is_empty() {
        println!("no projects (anclav project add {} <folder>)", profile.id);
    }
    for p in &profile.projects {
        let sync = syncs.iter().find(|s| s.name == p.name.as_str());
        let state = sync.map_or_else(
            || "not syncing (the machine is stopped)".to_owned(),
            |s| shown(&s.state),
        );
        let guest = p.guest_path(user.as_str());
        println!(
            "{:<20} {} <-> {guest}  {state}",
            p.name.as_str(),
            p.host_path.display()
        );
        if let Some(report) = sync.and_then(|s| s.report.as_ref()) {
            review::list(&profile.id, p.name.as_str(), report);
        }
    }
    Ok(())
}

/// Gives a running machine the new list at once.
fn apply(ctx: &Ctx, id: &ProfileId) -> Result<()> {
    ctx.prepare_secrets_for_profile_id(id);
    if ctx.machines().update_projects(id)? {
        println!("the running machine syncs the new list now");
    }
    Ok(())
}

pub fn run(ctx: &Ctx, cmd: ProjectCmd) -> Result<()> {
    let svc = ctx.profile_service();
    match cmd {
        ProjectCmd::Add {
            id: i,
            folder,
            name,
            ignore,
            allow_private_keys,
            keep_git_identity,
        } => {
            let layout = Layout::from_env();
            let folder = layout
                .project_folder(&folder)
                .with_context(|| format!("use {} as a project", folder.display()))?;
            let pid = id(&i)?;
            let options = ProjectOptions {
                name: name.as_deref(),
                ignore,
                allow_private_keys,
                keep_git_identity,
                guard: &layout.folder_guard()?,
            };
            let repo = folder.join(".git").exists();
            let tokens = token_files(&folder);
            let p = svc.add_project(&pid, folder, options, &mut rng())?;
            if repo {
                println!(
                    "note: the repository's history goes into the machine with it, including \
                     the names and emails of its commits' authors"
                );
            }
            if !tokens.is_empty() {
                println!(
                    "note: {} often hold tokens and go into the machine as project files; \
                     `--ignore` keeps such names on this computer (e.g. --ignore '.env*')",
                    tokens.join(", ")
                );
            }
            apply(ctx, &pid)?;
            list(ctx, &p)
        }
        ProjectCmd::Rm { id: i, name } => {
            let pid = id(&i)?;
            let p = svc.remove_project(&pid, &name)?;
            crate::host_build::revoke_project(ctx, &pid, &name)?;
            apply(ctx, &pid)?;
            list(ctx, &p)
        }
        ProjectCmd::List { id: i } => list(ctx, &svc.get(&id(&i)?)?),
        ProjectCmd::Diff { id: i, name, path } => {
            let pid = id(&i)?;
            ctx.prepare_secrets_for_profile_id(&pid);
            let seen = ctx.review().look(&pid, &name, &path)?;
            review::show(&pid, &name, &path, &seen);
            Ok(())
        }
        ProjectCmd::Accept {
            id: i,
            name,
            path,
            hash,
        } => {
            let pid = id(&i)?;
            ctx.prepare_secrets_for_profile_id(&pid);
            ctx.review().accept(&pid, &name, &path, &hash)?;
            println!(
                "{} from the machine is applied on this computer with the next sync",
                shown(&path)
            );
            Ok(())
        }
    }
}
