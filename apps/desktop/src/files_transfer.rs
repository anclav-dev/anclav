//! Moving the machine's files to and from this computer (ADR 0017). The person
//! picks every place here in the system's panels; the page never names a path
//! of this computer (a picked file is a token, as a project's folder is). Each
//! transfer reports its progress on its channel and stops when the page
//! cancels it by the id it gave.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use anclav_app::Progress;
use anclav_domain::{GuestPath, UPLOAD_FILES_MAX, suggested_name};
use rand::{Rng, rng};
use serde::Serialize;
use tauri::AppHandle;
use tauri::ipc::Channel;

use crate::clipboard_files::{self, ClipboardPayload};
use crate::dialogs;
use crate::error::{Code, CommandError, CommandResult};
use crate::files::{entry_name, guest_path};
use crate::off_main;
use crate::views::profile_id;

/// What a download of a folder is saved as.
const FOLDER_EXTENSION: &str = "tar";
/// Picked files kept for their uploads: the last two picks' worth.
const PICKS_KEPT: usize = 2 * UPLOAD_FILES_MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferEvent {
    pub done: u64,
    pub total: Option<u64>,
}

/// A file the person picked to upload: its token, name and size.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PickedFile {
    pub token: String,
    pub name: String,
    pub size: u64,
}

/// A staged host file waiting for upload; drops its private temp dir (if any)
/// once uploaded, evicted, or when the app exits.
#[derive(Debug)]
struct PickedEntry {
    path: PathBuf,
    temp_dir: Option<PathBuf>,
}

impl Drop for PickedEntry {
    fn drop(&mut self) {
        if let Some(dir) = &self.temp_dir {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// The transfers under way (their cancel switches, by the page's ids) and the
/// files picked to upload (by token, until uploaded).
#[derive(Debug, Default)]
pub struct Transfers {
    running: Mutex<HashMap<String, Arc<AtomicBool>>>,
    picked: Mutex<Vec<(String, PickedEntry)>>,
}

impl Transfers {
    fn start(&self, transfer: &str) -> Running<'_> {
        let cancelled = Arc::new(AtomicBool::new(false));
        self.running().insert(transfer.to_owned(), Arc::clone(&cancelled));
        Running {
            transfers: self,
            id: transfer.to_owned(),
            cancelled,
        }
    }

    fn running(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<AtomicBool>>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn pick(&self, path: PathBuf) -> String {
        self.pick_entry(PickedEntry { path, temp_dir: None })
    }

    fn pick_temp(&self, path: PathBuf, temp_dir: PathBuf) -> String {
        self.pick_entry(PickedEntry {
            path,
            temp_dir: Some(temp_dir),
        })
    }

    fn pick_entry(&self, entry: PickedEntry) -> String {
        let token = format!("{:032x}", rng().random::<u128>());
        let mut picked = self.picked.lock().unwrap_or_else(PoisonError::into_inner);
        if picked.len() >= PICKS_KEPT {
            picked.remove(0);
        }
        picked.push((token.clone(), entry));
        token
    }

    /// The file `token` stands for, once.
    fn take(&self, token: &str) -> Option<PickedEntry> {
        let mut picked = self.picked.lock().unwrap_or_else(PoisonError::into_inner);
        let at = picked.iter().position(|(t, _)| t == token)?;
        Some(picked.remove(at).1)
    }
}

/// A transfer under way; forgotten when dropped.
struct Running<'t> {
    transfers: &'t Transfers,
    id: String,
    cancelled: Arc<AtomicBool>,
}

impl Running<'_> {
    /// Tells the page and says whether to go on.
    fn report(&self, events: &Channel<TransferEvent>, p: Progress) -> bool {
        let _ = events.send(TransferEvent {
            done: p.done,
            total: p.total,
        });
        !self.cancelled.load(Ordering::Relaxed)
    }
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.transfers.running().remove(&self.id);
    }
}

/// Saves `path` (a folder as a tar) where the person picks: false when they
/// cancelled the panel or the transfer.
#[tauri::command]
pub async fn files_download(
    app: AppHandle,
    id: String,
    path: String,
    folder: bool,
    title: String,
    transfer: String,
    events: Channel<TransferEvent>,
) -> CommandResult<bool> {
    let from = guest_path(&path)?;
    let name = suggested_name(from.name().as_ref().map_or("", |n| n.as_str()));
    let (name, extensions) = if folder {
        (format!("{name}.{FOLDER_EXTENSION}"), vec![FOLDER_EXTENSION])
    } else {
        (name, vec![])
    };
    let Some(to) = dialogs::save_file(&app, &title, &name, &extensions).await else {
        return Ok(false);
    };
    off_main::run(app, move |_, shared| {
        let running = shared.transfers.start(&transfer);
        let done = shared
            .core
            .files()
            .download(&profile_id(&id)?, from, &to, &|p| running.report(&events, p))?;
        Ok(done.is_some())
    })
    .await
}

fn pick_validated_paths(transfers: &Transfers, paths: Vec<PathBuf>) -> Vec<PickedFile> {
    let mut out = Vec::new();
    for path in paths.into_iter().take(UPLOAD_FILES_MAX) {
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        if !meta.is_file() || entry_name(name).is_err() {
            continue;
        }
        out.push(PickedFile {
            name: name.to_owned(),
            size: meta.len(),
            token: transfers.pick(path),
        });
    }
    out
}

/// The files the person picks to upload, by token.
#[tauri::command]
pub async fn files_pick_uploads(app: AppHandle, title: String) -> CommandResult<Vec<PickedFile>> {
    let paths = dialogs::pick_files(&app, &title).await;
    off_main::run(app, move |_, shared| {
        Ok(pick_validated_paths(&shared.transfers, paths))
    })
    .await
}

/// Reads copied host files (Finder `Cmd+C`) or a raw clipboard image
/// (screenshot / copied image) and stages them as upload tokens.
#[tauri::command]
pub async fn files_paste_clipboard(app: AppHandle) -> CommandResult<Vec<PickedFile>> {
    off_main::run(
        app,
        move |app, shared| match clipboard_files::read_files_or_image(app) {
            ClipboardPayload::Files(paths) => Ok(pick_validated_paths(&shared.transfers, paths)),
            ClipboardPayload::Image { bytes, format } => {
                let Some((path, temp_dir)) = clipboard_files::stage_image(&bytes, format) else {
                    return Ok(Vec::new());
                };
                let Ok(meta) = std::fs::metadata(&path) else {
                    let _ = std::fs::remove_dir_all(&temp_dir);
                    return Ok(Vec::new());
                };
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default()
                    .to_owned();
                if entry_name(&name).is_err() {
                    let _ = std::fs::remove_dir_all(&temp_dir);
                    return Ok(Vec::new());
                }
                let token = shared.transfers.pick_temp(path, temp_dir);
                Ok(vec![PickedFile {
                    token,
                    name,
                    size: meta.len(),
                }])
            }
            ClipboardPayload::Empty => Ok(Vec::new()),
        },
    )
    .await
}

/// Uploads a picked file into `folder`: false when the page cancelled it.
#[tauri::command]
#[allow(
    clippy::too_many_arguments,
    reason = "a Tauri command's arguments are the page's"
)]
pub async fn files_upload(
    app: AppHandle,
    id: String,
    folder: String,
    token: String,
    overwrite: bool,
    transfer: String,
    events: Channel<TransferEvent>,
) -> CommandResult<bool> {
    off_main::run(app, move |_, shared| {
        let folder: GuestPath = guest_path(&folder)?;
        let Some(from) = shared.transfers.take(&token) else {
            return Err(CommandError::new(Code::ChooseFilesAgain));
        };
        let name = entry_name(from.path.file_name().and_then(|n| n.to_str()).unwrap_or_default())?;
        let pid = profile_id(&id)?;
        let strip = shared.core.settings().is_ok_and(|s| s.strip_upload_metadata);
        let running = shared.transfers.start(&transfer);
        let done = shared.core.files().upload_with_strip(
            &pid,
            &from.path,
            folder,
            name,
            overwrite,
            strip,
            &|p| running.report(&events, p),
        )?;
        Ok(done.is_some())
    })
    .await
}

#[tauri::command]
pub fn files_cancel(shared: tauri::State<'_, crate::Shared>, transfer: String) {
    if let Some(cancelled) = shared.transfers.running().get(&transfer) {
        cancelled.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picked_file_is_known_by_its_token_once_and_only_the_recent_ones() {
        let t = Transfers::default();
        let first = t.pick("/Users/me/a.txt".into());
        assert!(t.take("/Users/me/a.txt").is_none(), "never by its path");
        assert_eq!(t.take(&first).unwrap().path, PathBuf::from("/Users/me/a.txt"));
        assert!(t.take(&first).is_none());
        let old = t.pick("/old".into());
        for i in 0..PICKS_KEPT {
            t.pick(format!("/f{i}").into());
        }
        assert!(t.take(&old).is_none());
    }

    #[test]
    fn a_temp_picked_file_deletes_its_staging_dir_when_dropped() {
        let tmp = tempfile::tempdir().unwrap();
        let staging = tmp.path().join("anclav-paste-test");
        std::fs::create_dir(&staging).unwrap();
        let file = staging.join("pasted-20261214-092015.png");
        std::fs::write(&file, b"png").unwrap();

        let t = Transfers::default();
        let token = t.pick_temp(file.clone(), staging.clone());
        assert!(staging.exists());
        let entry = t.take(&token).unwrap();
        assert_eq!(entry.path, file);
        assert!(staging.exists());
        drop(entry);
        assert!(!staging.exists(), "temp staging dir must be removed on drop");
    }

    #[test]
    fn a_cancel_reaches_the_transfer_it_names() {
        let t = Transfers::default();
        let running = t.start("t1");
        t.running().get("t1").unwrap().store(true, Ordering::Relaxed);
        assert!(running.cancelled.load(Ordering::Relaxed));
        drop(running);
        assert!(t.running().is_empty(), "forgotten when over");
    }
}
