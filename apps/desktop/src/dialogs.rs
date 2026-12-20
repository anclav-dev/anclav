//! The system's open and save panels, as a sheet on the main window. `AppKit` wants them made
//! on the main thread; the answer is awaited off it, as Tauri's dialog plugin does.

use std::path::PathBuf;
#[cfg(feature = "desktop-ui")]
use std::pin::Pin;

#[cfg(feature = "desktop-ui")]
use tauri::Manager;
#[cfg(feature = "desktop-ui")]
use tauri::async_runtime::{block_on, channel};
use crate::AppHandle;

#[cfg(feature = "desktop-ui")]
use crate::window::MAIN;

#[cfg(feature = "desktop-ui")]
type Answer = Pin<Box<dyn Future<Output = Vec<PathBuf>> + Send>>;

enum Pick {
    File {
        title: String,
        extensions: Vec<String>,
    },
    Folder {
        title: String,
    },
    /// Any number of files, of any kind.
    Files {
        title: String,
    },
    Save {
        title: String,
        name: String,
        extensions: Vec<String>,
    },
}

#[cfg(all(not(feature = "desktop-ui"), feature = "headless-daemon"))]
async fn pick(_app: &AppHandle, what: Pick) -> Vec<PathBuf> {
    use anclav_win_bridge::FileDialogKind;

    let (kind, title, default_name, extensions) = match what {
        Pick::File { title, extensions } => (FileDialogKind::OpenFile, title, None, extensions),
        Pick::Files { title } => (FileDialogKind::OpenFiles, title, None, Vec::new()),
        Pick::Folder { title } => (FileDialogKind::OpenFolder, title, None, Vec::new()),
        Pick::Save {
            title,
            name,
            extensions,
        } => (FileDialogKind::SaveFile, title, Some(name), extensions),
    };
    crate::headless_daemon::host_actions::file_dialog(kind, title, default_name, extensions).await
}

#[cfg(all(not(feature = "desktop-ui"), not(feature = "headless-daemon")))]
#[allow(clippy::unused_async, reason = "matches desktop pick signature")]
async fn pick(_app: &AppHandle, _what: Pick) -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(feature = "desktop-ui")]
async fn pick(app: &AppHandle, what: Pick) -> Vec<PathBuf> {
    let (tx, mut rx) = channel::<Vec<PathBuf>>(1);
    let window = app.get_webview_window(MAIN);
    let shown = app.run_on_main_thread(move || {
        let mut dialog = rfd::AsyncFileDialog::new();
        if let Some(w) = &window {
            dialog = dialog.set_parent(w);
        }
        let answer: Answer = match what {
            Pick::File { title, extensions } => {
                let dialog = dialog.set_title(title);
                // No filter for any kind: an empty one would allow none.
                let dialog = if extensions.is_empty() {
                    dialog
                } else {
                    dialog.add_filter("", &extensions)
                };
                one(dialog.pick_file())
            }
            Pick::Folder { title } => one(dialog.set_title(title).pick_folder()),
            Pick::Files { title } => {
                let picked = dialog.set_title(title).pick_files();
                Box::pin(async move { paths(picked.await.unwrap_or_default()) })
            }
            Pick::Save {
                title,
                name,
                extensions,
            } => {
                let dialog = dialog.set_title(title).set_file_name(name);
                // No filter for any kind: an empty one would allow none.
                let dialog = if extensions.is_empty() {
                    dialog
                } else {
                    dialog.add_filter("", &extensions)
                };
                one(dialog.save_file())
            }
        };
        std::thread::spawn(move || {
            let _ = tx.blocking_send(block_on(answer));
        });
    });
    if shown.is_err() {
        return Vec::new();
    }
    rx.recv().await.unwrap_or_default()
}

#[cfg(feature = "desktop-ui")]
fn one(picked: impl Future<Output = Option<rfd::FileHandle>> + Send + 'static) -> Answer {
    Box::pin(async move { paths(picked.await.into_iter().collect()) })
}

#[cfg(feature = "desktop-ui")]
fn paths(handles: Vec<rfd::FileHandle>) -> Vec<PathBuf> {
    handles.into_iter().map(|h| h.path().to_path_buf()).collect()
}

pub async fn pick_file(app: &AppHandle, title: &str, extensions: &[&str]) -> Option<PathBuf> {
    let extensions = extensions.iter().map(|e| (*e).to_owned()).collect();
    pick(
        app,
        Pick::File {
            title: title.to_owned(),
            extensions,
        },
    )
    .await
    .pop()
}

/// Files of any kind, as many as the person picks.
pub async fn pick_files(app: &AppHandle, title: &str) -> Vec<PathBuf> {
    pick(
        app,
        Pick::Files {
            title: title.to_owned(),
        },
    )
    .await
}

/// Where to save a new file, named `name` at first; of any kind without `extensions`.
pub async fn save_file(app: &AppHandle, title: &str, name: &str, extensions: &[&str]) -> Option<PathBuf> {
    let extensions = extensions.iter().map(|e| (*e).to_owned()).collect();
    pick(
        app,
        Pick::Save {
            title: title.to_owned(),
            name: name.to_owned(),
            extensions,
        },
    )
    .await
    .pop()
}

pub async fn pick_folder(app: &AppHandle, title: &str) -> Option<PathBuf> {
    pick(
        app,
        Pick::Folder {
            title: title.to_owned(),
        },
    )
    .await
    .pop()
}
