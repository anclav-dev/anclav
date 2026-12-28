//! Desktop IPC commands for local APFS copy-on-write disk snapshots and 1-click rollback.

use crate::AppHandle;
use anclav_domain::{SnapshotError, SnapshotId, SnapshotMeta};
use serde::Serialize;

use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;
use crate::views;

/// One local disk snapshot as sent to the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotView {
    pub id: String,
    pub name: String,
    pub created_at_secs: u64,
    pub encrypted: bool,
    pub size_bytes: u64,
}

impl From<SnapshotMeta> for SnapshotView {
    fn from(m: SnapshotMeta) -> Self {
        Self {
            id: m.id.into(),
            name: m.name,
            created_at_secs: m.created_at_secs,
            encrypted: m.encrypted,
            size_bytes: m.size_bytes,
        }
    }
}

fn snapshot_id(raw: &str) -> CommandResult<SnapshotId> {
    SnapshotId::try_from(raw).map_err(|e| command_error(&e))
}

/// Maps domain snapshot validation and safety errors to structured UI codes.
pub(crate) fn command_error(err: &SnapshotError) -> CommandError {
    match err {
        SnapshotError::NotFound(_) => CommandError::new(Code::SnapshotNotFound),
        SnapshotError::InvalidId { max } => CommandError::new(Code::Snapshot)
            .with("why", "invalidId")
            .with("max", max),
        SnapshotError::EmptyName => CommandError::new(Code::Snapshot).with("why", "emptyName"),
        SnapshotError::NameTooLong { max } => CommandError::new(Code::Snapshot)
            .with("why", "nameTooLong")
            .with("max", max),
        SnapshotError::ControlChars => CommandError::new(Code::Snapshot).with("why", "controlChars"),
        SnapshotError::TooMany { max } => CommandError::new(Code::Snapshot)
            .with("why", "tooMany")
            .with("max", max),
        SnapshotError::BackupRequired => CommandError::new(Code::Snapshot).with("why", "backupRequired"),
        SnapshotError::InvalidDiskSize => CommandError::new(Code::Snapshot).with("why", "invalidDiskSize"),
        SnapshotError::RestoreAfterBackup { id, .. } => CommandError::new(Code::Snapshot)
            .with("why", "restoreAfterBackup")
            .with("id", id),
        SnapshotError::NoDisk => CommandError::new(Code::Snapshot).with("why", "noDisk"),
        SnapshotError::EncryptionMismatch => {
            CommandError::new(Code::Snapshot).with("why", "encryptionMismatch")
        }
        SnapshotError::ContainerMounted => CommandError::new(Code::Snapshot).with("why", "containerMounted"),
        SnapshotError::LocalOnly => CommandError::new(Code::Snapshot).with("why", "localOnly"),
    }
}

#[tauri::command]
pub async fn list_snapshots(app: AppHandle, id: String) -> CommandResult<Vec<SnapshotView>> {
    off_main::run(app, move |_, shared| {
        let pid = views::profile_id(&id)?;
        let items = shared.core.snapshots().list(&pid)?;
        Ok(items.into_iter().map(SnapshotView::from).collect())
    })
    .await
}

#[tauri::command]
pub async fn create_snapshot(
    app: AppHandle,
    id: String,
    name: Option<String>,
) -> CommandResult<SnapshotView> {
    off_main::run(app, move |_, shared| {
        let pid = views::profile_id(&id)?;
        if shared.machines.doing(pid.as_str()).is_some() {
            return Err(CommandError::new(Code::Busy));
        }
        let meta = shared.core.snapshots().create(&pid, name.as_deref())?;
        Ok(SnapshotView::from(meta))
    })
    .await
}

#[tauri::command]
pub async fn restore_snapshot(
    app: AppHandle,
    id: String,
    snapshot_id: String,
    with_backup: Option<bool>,
) -> CommandResult<SnapshotView> {
    off_main::run(app, move |_, shared| {
        let pid = views::profile_id(&id)?;
        if shared.machines.doing(pid.as_str()).is_some() {
            return Err(CommandError::new(Code::Busy));
        }
        let sid = self::snapshot_id(&snapshot_id)?;
        let (meta, _) =
            shared
                .core
                .snapshots()
                .restore_with_options(&pid, &sid, with_backup.unwrap_or_default())?;
        Ok(SnapshotView::from(meta))
    })
    .await
}

#[tauri::command]
pub async fn delete_snapshot(app: AppHandle, id: String, snapshot_id: String) -> CommandResult<()> {
    off_main::run(app, move |_, shared| {
        let pid = views::profile_id(&id)?;
        let sid = self::snapshot_id(&snapshot_id)?;
        shared.core.snapshots().delete(&pid, &sid)?;
        Ok(())
    })
    .await
}
