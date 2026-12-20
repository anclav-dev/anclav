//! Moving the machine's files to and from this computer (ADR 0017). The person
//! picks every place here in the system's panels; the page never names a path
//! of this computer (a picked file is a token, as a project's folder is). Each
//! transfer reports its progress on its channel and stops when the page
//! cancels it by the id it gave.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use anclav_app::Progress;
use anclav_domain::{GuestPath, UPLOAD_FILES_MAX, suggested_name};
use rand::{Rng, rng};
use serde::Serialize;
use crate::AppHandle;
use tauri::ipc::Channel;

#[cfg(not(feature = "headless-daemon"))]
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
/// Bounded memory for cancel requests that arrive before `Transfers::start`.
const PRE_CANCELLED_MAX: usize = 64;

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

/// A staged host file waiting for upload; drops its private temp dir or
/// ephemeral pasted file (if any) once uploaded, evicted, discarded, or on exit.
#[derive(Debug)]
struct PickedEntry {
    path: PathBuf,
    temp_dir: Option<PathBuf>,
    ephemeral_file: bool,
}

impl Drop for PickedEntry {
    fn drop(&mut self) {
        if let Some(dir) = &self.temp_dir {
            let _ = std::fs::remove_dir_all(dir);
        } else if self.ephemeral_file {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

#[derive(Debug, Default)]
struct ActiveTransfers {
    running: HashMap<String, Arc<AtomicBool>>,
    pre_cancelled: VecDeque<String>,
}

/// The transfers under way (their cancel switches, by the page's ids) and the
/// files picked to upload (by token, until uploaded).
#[derive(Debug, Default)]
pub struct Transfers {
    active: Mutex<ActiveTransfers>,
    picked: Mutex<Vec<(String, PickedEntry)>>,
}

impl Transfers {
    fn start(&self, transfer: &str) -> Running<'_> {
        let mut active = self.active();
        let was_cancelled = active
            .pre_cancelled
            .iter()
            .position(|id| id == transfer)
            .is_some_and(|pos| {
                active.pre_cancelled.remove(pos);
                true
            });
        let cancelled = Arc::new(AtomicBool::new(was_cancelled));
        active.running.insert(transfer.to_owned(), Arc::clone(&cancelled));
        Running {
            transfers: self,
            id: transfer.to_owned(),
            cancelled,
        }
    }

    fn cancel(&self, transfer: &str) {
        let mut active = self.active();
        if let Some(cancelled) = active.running.get(transfer) {
            cancelled.store(true, Ordering::Relaxed);
            return;
        }
        if !active.pre_cancelled.iter().any(|id| id == transfer) {
            while active.pre_cancelled.len() >= PRE_CANCELLED_MAX {
                active.pre_cancelled.pop_front();
            }
            active.pre_cancelled.push_back(transfer.to_owned());
        }
    }

    fn active(&self) -> std::sync::MutexGuard<'_, ActiveTransfers> {
        self.active.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn pick(&self, path: PathBuf) -> String {
        self.pick_entry(PickedEntry { path, temp_dir: None, ephemeral_file: false })
    }

    fn pick_temp(&self, path: PathBuf, temp_dir: PathBuf) -> String {
        self.pick_entry(PickedEntry { path, temp_dir: Some(temp_dir), ephemeral_file: false })
    }

    fn pick_ephemeral_file(&self, path: PathBuf) -> String {
        self.pick_entry(PickedEntry { path, temp_dir: None, ephemeral_file: true })
    }

    fn pick_entry(&self, entry: PickedEntry) -> String {
        let token = format!("{:032x}", rng().random::<u128>());
        let evicted = {
            let mut picked = self.picked.lock().unwrap_or_else(PoisonError::into_inner);
            let old = (picked.len() >= PICKS_KEPT).then(|| picked.remove(0));
            picked.push((token.clone(), entry));
            old
        };
        drop(evicted);
        token
    }

    /// The file `token` stands for, once.
    fn take(&self, token: &str) -> Option<PickedEntry> {
        let mut picked = self.picked.lock().unwrap_or_else(PoisonError::into_inner);
        let at = picked.iter().position(|(t, _)| t == token)?;
        Some(picked.remove(at).1)
    }

    /// Drops the named upload tokens, cleaning up any staged temp dirs outside the lock.
    pub(crate) fn discard(&self, tokens: &[String]) {
        if tokens.is_empty() {
            return;
        }
        let mut removed = Vec::new();
        {
            let mut picked = self.picked.lock().unwrap_or_else(PoisonError::into_inner);
            let mut i = 0;
            while i < picked.len() {
                if tokens.iter().any(|t| t == &picked[i].0) {
                    removed.push(picked.remove(i));
                } else {
                    i += 1;
                }
            }
        }
        drop(removed);
    }

    /// Drops all remaining staged upload tokens (called on app exit).
    pub(crate) fn clear_picked(&self) {
        let all: Vec<_> = self
            .picked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .drain(..)
            .collect();
        drop(all);
    }
}

/// A transfer under way; forgotten when dropped.
struct Running<'t> {
    transfers: &'t Transfers,
    id: String,
    cancelled: Arc<AtomicBool>,
}

impl Running<'_> {
    fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    /// Tells the page and says whether to go on.
    fn report(&self, app: &AppHandle, events: &Channel<TransferEvent>, p: Progress) -> bool {
        let ev = TransferEvent {
            done: p.done,
            total: p.total,
        };
        #[cfg(not(feature = "headless-daemon"))]
        {
            let _ = app;
            let _ = events.send(ev);
        }
        #[cfg(feature = "headless-daemon")]
        {
            let _ = events;
            use tauri::Emitter;
            let _ = app.emit(
                "win-transfer-event",
                serde_json::json!({ "transfer": &self.id, "event": &ev }),
            );
        }
        !self.is_cancelled()
    }
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.transfers.active().running.remove(&self.id);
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
    off_main::run(app, move |app, shared| {
        let running = shared.transfers.start(&transfer);
        if running.is_cancelled() {
            return Ok(false);
        }
        let done = shared
            .core
            .files()
            .download(&profile_id(&id)?, from, &to, &|p| {
                running.report(app, &events, p)
            })?;
        Ok(done.is_some())
    })
    .await
}

fn pick_validated_paths(transfers: &Transfers, paths: Vec<PathBuf>, ephemeral: bool) -> Vec<PickedFile> {
    let mut out = Vec::new();
    for path in paths {
        if out.len() >= UPLOAD_FILES_MAX {
            if ephemeral {
                let _ = std::fs::remove_file(&path);
            }
            continue;
        }
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_owned();
        if !meta.is_file() || entry_name(&name).is_err() {
            if ephemeral && meta.is_file() { let _ = std::fs::remove_file(&path); }
            continue;
        }
        let token = if ephemeral { transfers.pick_ephemeral_file(path) } else { transfers.pick(path) };
        out.push(PickedFile { name, size: meta.len(), token });
    }
    out
}

/// The files the person picks to upload, by token.
#[tauri::command]
pub async fn files_pick_uploads(app: AppHandle, title: String) -> CommandResult<Vec<PickedFile>> {
    let paths = dialogs::pick_files(&app, &title).await;
    off_main::run(app, move |_, shared| Ok(pick_validated_paths(&shared.transfers, paths, false)))
        .await
}

/// Reads copied host files (Finder `Cmd+C`, Explorer `Ctrl+C`) or a raw clipboard image
/// (screenshot / copied image) and stages them as upload tokens.
#[tauri::command]
pub async fn files_paste_clipboard(app: AppHandle) -> CommandResult<Vec<PickedFile>> {
    off_main::run(app, move |app, shared| {
        #[cfg(feature = "headless-daemon")]
        {
            let _ = app;
            let (paths, ephemeral) = crate::headless_daemon::host_actions::read_clipboard_files()
                .unwrap_or_default();
            Ok(pick_validated_paths(&shared.transfers, paths, ephemeral))
        }
        #[cfg(not(feature = "headless-daemon"))]
        match clipboard_files::read_files_or_image(app) {
            ClipboardPayload::Files(paths) => Ok(pick_validated_paths(&shared.transfers, paths, false)),
            ClipboardPayload::Image { bytes, format } => {
                let Some((path, temp_dir)) = clipboard_files::stage_image(&bytes, format) else {
                    return Ok(Vec::new());
                };
                let Ok(meta) = std::fs::metadata(&path) else {
                    let _ = std::fs::remove_dir_all(&temp_dir);
                    return Ok(Vec::new());
                };
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_owned();
                if entry_name(&name).is_err() {
                    let _ = std::fs::remove_dir_all(&temp_dir);
                    return Ok(Vec::new());
                }
                let token = shared.transfers.pick_temp(path, temp_dir);
                Ok(vec![PickedFile { token, name, size: meta.len() }])
            }
            ClipboardPayload::Empty => Ok(Vec::new()),
        }
    })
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
    off_main::run(app, move |app, shared| {
        let folder: GuestPath = guest_path(&folder)?;
        // Unreadable settings never mean "keep the metadata" (W24-01); read
        // before the chosen files are taken, so a retry still has them.
        let strip = shared.core.settings()?.strip_upload_metadata;
        let Some(from) = shared.transfers.take(&token) else {
            return Err(CommandError::new(Code::ChooseFilesAgain));
        };
        let name = entry_name(from.path.file_name().and_then(|n| n.to_str()).unwrap_or_default())?;
        let pid = profile_id(&id)?;
        let running = shared.transfers.start(&transfer);
        if running.is_cancelled() {
            return Ok(false);
        }
        let done = shared.core.files().upload_with_strip(
            &pid,
            &from.path,
            folder,
            name,
            overwrite,
            strip,
            &|p| running.report(app, &events, p),
        )?;
        Ok(done.is_some())
    })
    .await
}

/// Drops un-uploaded upload tokens, immediately cleaning up any staged temp dirs.
#[tauri::command]
pub async fn files_discard_uploads(app: AppHandle, tokens: Vec<String>) -> CommandResult<()> {
    off_main::run(app, move |_, shared| {
        shared.transfers.discard(&tokens);
        Ok(())
    })
    .await
}

#[tauri::command]
pub fn files_cancel(shared: tauri::State<'_, crate::Shared>, transfer: String) {
    shared.transfers.cancel(&transfer);
}

#[cfg(test)]
#[path = "files_transfer_tests.rs"]
mod tests;
