//! Implements [`anclav_win_bridge::HostActionHandler`] on the Windows desktop shell,
//! servicing reverse host-action requests initiated by `anclav-daemon` inside WSL2
//! (ephemeral clipboard, native `rfd` dialogs, Explorer reveal, Windows Terminal,
//! and DPAPI master-key rotation).

use std::path::PathBuf;
use std::time::Duration;

use anclav_win_bridge::{
    BoxFuture, FileDialogKind, HostAction, HostActionHandler, HostActionOutput,
};
use anclav_win_host::{SealedKeyStore, windows_to_wsl, wsl_to_windows};
use tauri::{AppHandle, Manager};
use zeroize::Zeroizing;

use crate::win_app::dpapi::WindowsDpapiProtector;
use crate::win_app::engine::vault_key_path;
use crate::win_app::os_ops::{
    launch_external_terminal, reject_windows_reparse, reject_windows_reparse_save,
    reveal_windows_path,
};
use crate::win_app::{MAIN_WINDOW, win32_clipboard};

#[derive(Debug, Clone)]
pub(crate) struct WinHostActionHandler {
    app: AppHandle,
}

impl WinHostActionHandler {
    pub(crate) fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl HostActionHandler for WinHostActionHandler {
    fn handle(&self, action: HostAction) -> BoxFuture<'_, Result<HostActionOutput, String>> {
        Box::pin(async move {
            match action {
                HostAction::ClipboardWrite {
                    text,
                    ephemeral_ttl_ms,
                } => {
                    let secret = Zeroizing::new(text);
                    tokio::task::spawn_blocking(move || match ephemeral_ttl_ms {
                        Some(ms) => {
                            win32_clipboard::write_ephemeral(&secret, Duration::from_millis(ms))
                        }
                        None => win32_clipboard::write_utf8(&secret),
                    })
                    .await
                    .map_err(|e| format!("clipboard task failed: {e}"))??;
                    Ok(HostActionOutput::Ack)
                }
                HostAction::ClipboardClearEphemeral => {
                    tokio::task::spawn_blocking(win32_clipboard::clear_ephemeral_now)
                        .await
                        .map_err(|e| format!("clipboard clear task failed: {e}"))?;
                    Ok(HostActionOutput::Ack)
                }
                HostAction::ReadClipboardFilesOrImage => {
                    let clip =
                        tokio::task::spawn_blocking(win32_clipboard::read_files_or_image_wsl)
                            .await
                            .map_err(|e| format!("clipboard read task failed: {e}"))??;
                    Ok(HostActionOutput::ClipboardFiles {
                        paths: clip.paths,
                        ephemeral: clip.ephemeral,
                    })
                }
                HostAction::FileDialog {
                    kind,
                    title,
                    default_name,
                    extensions,
                } => {
                    let paths =
                        run_file_dialog(&self.app, kind, title, default_name, extensions).await?;
                    Ok(HostActionOutput::Paths { paths })
                }
                HostAction::RevealPath { wsl_path } => {
                    let win_path = wsl_to_windows(&wsl_path).map_err(|e| e.to_string())?;
                    tokio::task::spawn_blocking(move || reveal_windows_path(&win_path))
                        .await
                        .map_err(|e| format!("reveal task failed: {e}"))?
                        .map_err(shell_err_msg)?;
                    Ok(HostActionOutput::Ack)
                }
                HostAction::OpenTerminal { profile_id } => {
                    tokio::task::spawn_blocking(move || launch_external_terminal(&profile_id))
                        .await
                        .map_err(|e| format!("terminal launch task failed: {e}"))?
                        .map_err(shell_err_msg)?;
                    Ok(HostActionOutput::Ack)
                }
                HostAction::SaveVaultMasterKey { key } => {
                    tokio::task::spawn_blocking(move || {
                        let path =
                            vault_key_path().ok_or_else(|| "LOCALAPPDATA is unset".to_owned())?;
                        SealedKeyStore::new(path, WindowsDpapiProtector)
                            .save(key.as_bytes())
                            .map_err(|e| e.to_string())
                    })
                    .await
                    .map_err(|e| format!("vault key save task failed: {e}"))??;
                    Ok(HostActionOutput::Ack)
                }
            }
        })
    }
}

async fn run_file_dialog(
    app: &AppHandle,
    kind: FileDialogKind,
    title: String,
    default_name: Option<String>,
    extensions: Vec<String>,
) -> Result<Vec<String>, String> {
    let mut dialog = rfd::AsyncFileDialog::new();
    if !title.is_empty() {
        dialog = dialog.set_title(&title);
    }
    if let Some(name) = default_name.as_deref()
        && !name.is_empty()
    {
        dialog = dialog.set_file_name(name);
    }
    let clean_exts: Vec<String> = extensions
        .into_iter()
        .map(|ext| ext.trim().trim_start_matches('.').to_owned())
        .filter(|ext| !ext.is_empty())
        .collect();
    if !clean_exts.is_empty() {
        dialog = dialog.add_filter("", &clean_exts);
    }
    if let Some(main_win) = app.get_webview_window(MAIN_WINDOW) {
        dialog = dialog.set_parent(&main_win);
    }

    let is_save = matches!(kind, FileDialogKind::SaveFile);
    let picked: Vec<PathBuf> = match kind {
        FileDialogKind::OpenFile => dialog
            .pick_file()
            .await
            .map(|h| vec![h.path().to_path_buf()])
            .unwrap_or_default(),
        FileDialogKind::OpenFiles => dialog
            .pick_files()
            .await
            .map(|hs| hs.into_iter().map(|h| h.path().to_path_buf()).collect())
            .unwrap_or_default(),
        FileDialogKind::OpenFolder => dialog
            .pick_folder()
            .await
            .map(|h| vec![h.path().to_path_buf()])
            .unwrap_or_default(),
        FileDialogKind::SaveFile => dialog
            .save_file()
            .await
            .map(|h| vec![h.path().to_path_buf()])
            .unwrap_or_default(),
    };

    if picked.is_empty() {
        return Ok(Vec::new());
    }
    tokio::task::spawn_blocking(move || {
        let mut translated = Vec::with_capacity(picked.len());
        for path in picked {
            let wsl_path = windows_to_wsl(&path.to_string_lossy()).map_err(|e| e.to_string())?;
            if is_save {
                reject_windows_reparse_save(&path).map_err(shell_err_msg)?;
            } else {
                reject_windows_reparse(&path).map_err(shell_err_msg)?;
            }
            translated.push(wsl_path);
        }
        Ok(translated)
    })
    .await
    .map_err(|e| format!("file dialog validation task failed: {e}"))?
}

fn shell_err_msg(err: anclav_win_host::WinShellError) -> String {
    err.params["detail"]
        .as_str()
        .map_or(err.code, str::to_owned)
}
