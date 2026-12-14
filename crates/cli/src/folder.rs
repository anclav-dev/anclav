//! `anclav folder`: manage profile folders and profile-to-folder assignments.

use std::collections::HashMap;

use anclav_domain::{FOLDER_COLOR_MIN, FolderId, ProfileId};
use anyhow::Result;
use clap::{ArgGroup, Subcommand};
use rand::rng;

use crate::ctx::Ctx;

#[derive(Subcommand, Debug)]
pub enum FolderCmd {
    /// List profile folders and how many profiles each holds.
    List,
    /// Create a new profile folder.
    Add {
        /// Folder name.
        name: String,
        /// Tag color slot (1..=8).
        #[arg(long, default_value_t = FOLDER_COLOR_MIN)]
        color: u8,
    },
    /// Rename a folder (and optionally update its color slot).
    Rename {
        id: String,
        name: String,
        /// Optional replacement color slot (1..=8); keeps the existing color when omitted.
        #[arg(long)]
        color: Option<u8>,
    },
    /// Delete a folder (unassigns its profiles without deleting them).
    Rm { id: String },
    /// Assign a profile to a folder, or clear its folder with `--clear`.
    #[command(group = ArgGroup::new("target").required(true).args(["folder", "clear"]))]
    Assign {
        profile: String,
        /// Target folder id.
        folder: Option<String>,
        /// Remove the profile from any folder.
        #[arg(long)]
        clear: bool,
    },
}

pub fn run(ctx: &Ctx, cmd: FolderCmd) -> Result<()> {
    let svc = ctx.folder_service();
    match cmd {
        FolderCmd::List => {
            let folders = svc.list()?;
            if folders.is_empty() {
                println!("no folders");
                return Ok(());
            }
            let counts = profile_counts(ctx)?;
            for f in &folders {
                let count = counts.get(&f.id).copied().unwrap_or(0);
                let noun = if count == 1 { "profile" } else { "profiles" };
                println!(
                    "{:<18} {:<24} color:{}  {count} {noun}",
                    f.id.as_str(),
                    f.name.as_str(),
                    f.color,
                );
            }
        }
        FolderCmd::Add { name, color } => {
            let created = svc.create(&name, color, &mut rng())?;
            println!(
                "created folder {} ({}) color:{}",
                created.name, created.id, created.color
            );
        }
        FolderCmd::Rename { id, name, color } => {
            let fid = FolderId::try_from(id.as_str())?;
            let updated = svc.rename_opt(&fid, &name, color)?;
            println!(
                "renamed folder {} ({}) color:{}",
                updated.name, updated.id, updated.color
            );
        }
        FolderCmd::Rm { id } => {
            let fid = FolderId::try_from(id.as_str())?;
            let cleared = svc.delete(&fid)?;
            if cleared.is_empty() {
                println!("removed folder {fid}");
            } else {
                println!("removed folder {fid} (unassigned {} profile(s))", cleared.len());
            }
        }
        FolderCmd::Assign {
            profile,
            folder,
            clear,
        } => {
            let pid = ProfileId::try_from(profile.as_str())?;
            let target = if clear {
                None
            } else {
                folder.as_deref().map(FolderId::try_from).transpose()?
            };
            svc.assign_profile(&pid, target.as_ref())?;
            match target {
                Some(fid) => println!("assigned profile {pid} to folder {fid}"),
                None => println!("cleared folder for profile {pid}"),
            }
        }
    }
    Ok(())
}

fn profile_counts(ctx: &Ctx) -> Result<HashMap<FolderId, usize>> {
    let mut counts: HashMap<FolderId, usize> = HashMap::new();
    for p in ctx.profile_service().list()? {
        if let Some(fid) = p.folder {
            *counts.entry(fid).or_default() += 1;
        }
    }
    Ok(counts)
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    #[test]
    fn folder_create_rename_assign_clear_and_delete_end_to_end() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Ctx::for_tests(dir.path());
        let profile = ctx
            .profile_service()
            .create("Alpha", &mut StdRng::seed_from_u64(5))
            .unwrap();

        run(
            &ctx,
            FolderCmd::Add {
                name: "Clients".into(),
                color: 3,
            },
        )
        .unwrap();
        let folders = ctx.folder_service().list().unwrap();
        assert_eq!(folders.len(), 1);
        let fid = folders[0].id.clone();

        run(
            &ctx,
            FolderCmd::Rename {
                id: fid.as_str().into(),
                name: "Work".into(),
                color: None,
            },
        )
        .unwrap();
        let after_rename = ctx.folder_service().list().unwrap();
        assert_eq!(after_rename[0].name.as_str(), "Work");
        assert_eq!(after_rename[0].color, 3, "omitted color preserves existing slot");

        run(
            &ctx,
            FolderCmd::Assign {
                profile: profile.id.as_str().into(),
                folder: Some(fid.as_str().into()),
                clear: false,
            },
        )
        .unwrap();
        assert_eq!(
            ctx.profile_service().get(&profile.id).unwrap().folder,
            Some(fid.clone())
        );

        run(
            &ctx,
            FolderCmd::Assign {
                profile: profile.id.as_str().into(),
                folder: None,
                clear: true,
            },
        )
        .unwrap();
        assert_eq!(ctx.profile_service().get(&profile.id).unwrap().folder, None);

        // Re-assign then delete folder: profile stays alive with folder cleared.
        run(
            &ctx,
            FolderCmd::Assign {
                profile: profile.id.as_str().into(),
                folder: Some(fid.as_str().into()),
                clear: false,
            },
        )
        .unwrap();
        run(
            &ctx,
            FolderCmd::Rm {
                id: fid.as_str().into(),
            },
        )
        .unwrap();
        assert!(ctx.folder_service().list().unwrap().is_empty());
        assert_eq!(ctx.profile_service().get(&profile.id).unwrap().folder, None);
    }
}
