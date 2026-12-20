//! Profile folders: thin Tauri commands over `FolderService`, emitting
//! `folders` (and `profiles` when assignments change) to the main window.

use anclav_app::AppError;
use anclav_domain::{FolderError, FolderId, ProfileFolder};
use rand::rng;
use serde::Serialize;
use tauri::Emitter;
use crate::AppHandle;

use crate::Shared;
use crate::error::{Code, CommandError, CommandResult, Field};
use crate::off_main;
use crate::profile_rows::Scope;
use crate::views::{self, ProfileSummary};

/// The folder list changed; carries the whole list.
pub const FOLDERS_EVENT: &str = "folders";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderView {
    pub id: String,
    pub name: String,
    pub color: u8,
}

fn view(f: &ProfileFolder) -> FolderView {
    FolderView {
        id: f.id.to_string(),
        name: f.name.to_string(),
        color: f.color,
    }
}

fn folder_id(id: &str) -> CommandResult<FolderId> {
    FolderId::try_from(id).map_err(|_| CommandError::new(Code::FolderNotFound))
}

fn emit_folders(app: &AppHandle, shared: &Shared) {
    if let Ok(list) = shared.core.folders().list() {
        let views: Vec<FolderView> = list.iter().map(view).collect();
        let _ = app.emit_to(crate::window::MAIN, FOLDERS_EVENT, &views);
    }
}

/// Maps folder use-case errors to UI codes (`error_codes.rs` forwards here).
pub fn command_error(e: &AppError) -> CommandError {
    match e {
        AppError::FolderNotFound(_) | AppError::Folder(FolderError::Id) => {
            CommandError::new(Code::FolderNotFound)
        }
        AppError::Folder(FolderError::DuplicateName(name)) => CommandError::new(Code::FolderExists)
            .with("name", name)
            .on(Field::Name),
        AppError::Folder(FolderError::EmptyName) => CommandError::new(Code::FolderValue)
            .with("why", "empty")
            .on(Field::Name),
        AppError::Folder(FolderError::NameTooLong { max }) => CommandError::new(Code::FolderValue)
            .with("why", "tooLong")
            .with("max", max)
            .on(Field::Name),
        AppError::Folder(FolderError::ControlName) => CommandError::new(Code::FolderValue)
            .with("why", "control")
            .on(Field::Name),
        AppError::Folder(FolderError::Color) => CommandError::new(Code::FolderValue).with("why", "color"),
        AppError::Folder(FolderError::TooMany { max }) => CommandError::new(Code::FolderValue)
            .with("why", "tooMany")
            .with("max", max),
        other => CommandError::failed(other),
    }
}

#[tauri::command]
pub async fn list_folders(app: AppHandle) -> CommandResult<Vec<FolderView>> {
    off_main::run(app, |_, shared| {
        Ok(shared.core.folders().list()?.iter().map(view).collect())
    })
    .await
}

#[tauri::command]
pub async fn create_folder(app: AppHandle, name: String, color: u8) -> CommandResult<FolderView> {
    off_main::run(app, move |app, shared| {
        let folder = shared.core.folders().create(&name, color, &mut rng())?;
        emit_folders(app, shared);
        Ok(view(&folder))
    })
    .await
}

#[tauri::command]
pub async fn update_folder(app: AppHandle, id: String, name: String, color: u8) -> CommandResult<FolderView> {
    off_main::run(app, move |app, shared| {
        let fid = folder_id(&id)?;
        let folder = shared.core.folders().rename(&fid, &name, color)?;
        emit_folders(app, shared);
        Ok(view(&folder))
    })
    .await
}

#[tauri::command]
pub async fn delete_folder(app: AppHandle, id: String) -> CommandResult<()> {
    off_main::run(app, move |app, shared| {
        let fid = folder_id(&id)?;
        let affected = shared.core.folders().delete(&fid)?;
        emit_folders(app, shared);
        if !affected.is_empty() {
            let ids: Vec<String> = affected.into_iter().map(|p| p.to_string()).collect();
            shared.machines.publish(app, &shared.core, &Scope::Only(ids));
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn set_profile_folder(
    app: AppHandle,
    profile_id: String,
    folder_id: Option<String>,
) -> CommandResult<ProfileSummary> {
    off_main::run(app, move |app, shared| {
        let pid = views::profile_id(&profile_id)?;
        let fid = folder_id.as_deref().map(self::folder_id).transpose()?;
        let profile = shared.core.folders().assign_profile(&pid, fid.as_ref())?;
        shared
            .machines
            .publish(app, &shared.core, &Scope::one(profile.id.as_str()));
        Ok(crate::profiles::detail(shared, &profile)?.summary)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorKind;

    #[test]
    fn folder_errors_map_to_structured_codes() {
        let dup = command_error(&AppError::Folder(FolderError::DuplicateName("Work".into())));
        assert_eq!(
            (dup.kind, dup.code, dup.field),
            (ErrorKind::Exists, Code::FolderExists, Some(Field::Name))
        );
        assert_eq!(dup.params.get("name").map(String::as_str), Some("Work"));

        let empty = command_error(&AppError::Folder(FolderError::EmptyName));
        assert_eq!(
            (empty.kind, empty.code, empty.field),
            (ErrorKind::Invalid, Code::FolderValue, Some(Field::Name))
        );
        assert_eq!(empty.params.get("why").map(String::as_str), Some("empty"));

        let missing = command_error(&AppError::Folder(FolderError::Id));
        assert_eq!(
            (missing.kind, missing.code),
            (ErrorKind::NotFound, Code::FolderNotFound)
        );
    }
}
