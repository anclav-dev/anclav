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
    Restore { profile: String, snapshot_id: String },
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
        SnapshotCmd::Restore { profile, snapshot_id } => {
            let pid = ProfileId::try_from(profile.as_str())?;
            let sid = SnapshotId::try_from(snapshot_id.as_str())?;
            let meta = svc.restore(&pid, &sid)?;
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
