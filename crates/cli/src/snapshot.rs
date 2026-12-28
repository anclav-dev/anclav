//! CLI commands for local APFS copy-on-write disk snapshots and 1-click rollback.

use anclav_domain::{ProfileId, SnapshotId};
use anyhow::Result;
use clap::Subcommand;

use crate::ctx::Ctx;

/// Subcommands for `anclav snapshot`.
#[derive(Subcommand)]
pub enum SnapshotCmd {
    /// Take an instant APFS copy-on-write snapshot of a stopped local profile's disk.
    Create {
        profile: String,
        /// Optional human-readable label for this snapshot.
        #[arg(long)]
        name: Option<String>,
    },
    /// List snapshots of a local profile (newest first).
    List {
        profile: String,
        /// Output snapshot metadata as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Restore a stopped local profile's disk to a saved snapshot.
    Restore {
        profile: String,
        snapshot_id: String,
        /// Save the current disk first. Allows an older snapshot that may be truncated.
        #[arg(long)]
        with_backup: bool,
    },
    /// Delete a saved disk snapshot.
    Delete { profile: String, snapshot_id: String },
}

fn format_bytes(bytes: u64) -> String {
    const KIB: u64 = 1024;
    const MIB: u64 = 1024 * KIB;
    const GIB: u64 = 1024 * MIB;
    if bytes >= GIB {
        let tenths = bytes.saturating_mul(10) / GIB;
        format!("{}.{} GiB", tenths / 10, tenths % 10)
    } else if bytes >= MIB {
        format!("{} MiB", bytes / MIB)
    } else if bytes >= KIB {
        format!("{} KiB", bytes / KIB)
    } else {
        format!("{bytes} B")
    }
}

pub fn run(ctx: &Ctx, cmd: SnapshotCmd) -> Result<()> {
    let svc = ctx.snapshots();
    match cmd {
        SnapshotCmd::Create { profile, name } => {
            let pid = ProfileId::try_from(profile.as_str())?;
            let meta = svc.create(&pid, name.as_deref())?;
            println!(
                "Created snapshot {} ({}) — {}",
                meta.id,
                meta.name,
                format_bytes(meta.size_bytes)
            );
        }
        SnapshotCmd::List { profile, json } => {
            let pid = ProfileId::try_from(profile.as_str())?;
            let items = svc.list(&pid)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&items)?);
                return Ok(());
            }
            if items.is_empty() {
                println!("No snapshots for profile {pid}.");
                return Ok(());
            }
            for item in items {
                let enc = if item.encrypted { " [encrypted]" } else { "" };
                println!(
                    "{}\t{}\t{}\t{}{}",
                    item.id,
                    item.created_at_secs,
                    format_bytes(item.size_bytes),
                    item.name,
                    enc
                );
            }
        }
        SnapshotCmd::Restore {
            profile,
            snapshot_id,
            with_backup,
        } => {
            let pid = ProfileId::try_from(profile.as_str())?;
            let sid = SnapshotId::try_from(snapshot_id.as_str())?;
            let (meta, backup) = svc.restore_with_options(&pid, &sid, with_backup)?;
            if let Some(saved) = backup {
                println!("Saved the previous disk as snapshot {}.", saved.id);
            }
            println!("Restored profile {pid} to snapshot {} ({}).", meta.id, meta.name);
        }
        SnapshotCmd::Delete { profile, snapshot_id } => {
            let pid = ProfileId::try_from(profile.as_str())?;
            let sid = SnapshotId::try_from(snapshot_id.as_str())?;
            svc.delete(&pid, &sid)?;
            println!("Deleted snapshot {sid} from profile {pid}.");
        }
    }
    Ok(())
}

#[test]
fn older_snapshot_requires_a_restorable_backup_after_disk_growth() {
    use anclav_app::AppError;
    use anclav_domain::{SNAPSHOTS_MAX_PER_PROFILE, SnapshotError};
    use rand::SeedableRng;
    use std::fs;

    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let profile = ctx
        .profile_service()
        .create("work", &mut rand::rngs::StdRng::seed_from_u64(7))
        .unwrap();
    let id = &profile.id;
    let live = ctx.layout.profile(id).join("disk.raw");
    fs::write(&live, [1; 512]).unwrap();
    let svc = ctx.snapshots();
    let mut old = svc.create(id, None).unwrap();
    let saved = ctx.layout.snapshots(id).join(old.id.as_str()).join("disk.raw");
    for length in [0, 256, 1024] {
        fs::write(&saved, vec![1; length]).unwrap();
        assert!(matches!(
            svc.restore_with_options(id, &old.id, true),
            Err(AppError::Snapshot(SnapshotError::InvalidDiskSize))
        ));
        assert_eq!(svc.list(id).unwrap().len(), 1);
    }
    fs::write(&saved, [1; 512]).unwrap();
    old.logical_bytes = None;
    let meta = ctx.layout.snapshots(id).join(old.id.as_str()).join("meta.json");
    fs::write(meta, serde_json::to_vec(&old).unwrap()).unwrap();
    for len in [256, 512] {
        fs::write(&live, vec![2; len]).unwrap();
        assert!(matches!(
            svc.restore(id, &old.id),
            Err(AppError::Snapshot(SnapshotError::BackupRequired))
        ));
        assert_eq!(fs::read(&live).unwrap(), vec![2; len]);
    }
    fs::write(&live, [2; 1024]).unwrap();

    assert!(matches!(
        svc.restore(id, &old.id),
        Err(AppError::Snapshot(SnapshotError::BackupRequired))
    ));
    assert_eq!(svc.list(id).unwrap().len(), 1);
    assert_eq!(fs::read(&live).unwrap(), [2; 1024]);
    let (_, backup) = svc.restore_with_options(id, &old.id, true).unwrap();
    assert_eq!(fs::read(&live).unwrap(), [1; 512]);
    svc.restore(id, &backup.unwrap().id).unwrap();
    assert_eq!(fs::read(&live).unwrap(), [2; 1024]);

    for _ in 2..SNAPSHOTS_MAX_PER_PROFILE {
        svc.create(id, None).unwrap();
    }
    assert!(matches!(
        svc.restore_with_options(id, &old.id, true),
        Err(AppError::Snapshot(SnapshotError::TooMany { .. }))
    ));
    assert_eq!(fs::read(&live).unwrap(), [2; 1024]);
}
