//! The terminal's settings (Settings → Terminal), kept by the core in
//! `settings.json` and applied at once to every terminal: each window hears
//! the new ones. The fonts offered are the monospaced ones installed on this
//! computer.

use anclav_store_fs::TerminalSettings;
use tauri::Emitter;
use crate::AppHandle;

use crate::error::CommandResult;
use crate::off_main;

/// Every window with a terminal hears the new settings (carries them).
pub const CHANGED_EVENT: &str = "terminal-settings";

#[tauri::command]
pub async fn terminal_settings(app: AppHandle) -> CommandResult<TerminalSettings> {
    off_main::run(app, |_, shared| Ok(shared.core.settings()?.terminal)).await
}

/// Keeps the settings (brought into range) and tells every window.
#[tauri::command]
pub async fn set_terminal_settings(
    app: AppHandle,
    settings: TerminalSettings,
) -> CommandResult<TerminalSettings> {
    off_main::run(app, move |app, shared| {
        let s = shared
            .core
            .settings
            .update(|s| s.terminal = settings.normalized())?;
        let _ = app.emit(CHANGED_EVENT, &s.terminal);
        Ok(s.terminal)
    })
    .await
}

/// The families of the monospaced fonts installed, by name.
#[tauri::command]
pub async fn terminal_fonts(app: AppHandle) -> CommandResult<Vec<String>> {
    #[cfg(target_os = "macos")]
    {
        let (tx, rx) = std::sync::mpsc::channel();
        // `AppKit`'s font manager lives on the main thread.
        app.run_on_main_thread(move || {
            let _ = tx.send(monospaced());
        })
        .map_err(crate::error::CommandError::failed)?;
        tauri::async_runtime::spawn_blocking(move || rx.recv().unwrap_or_default())
            .await
            .map_err(crate::error::CommandError::failed)
    }
    // `fc-list` is a program to wait for: never on the main thread, where it
    // would hold every window (seconds with a cold font cache).
    #[cfg(not(target_os = "macos"))]
    off_main::run(app, |_, _| Ok(monospaced())).await
}

#[cfg(target_os = "macos")]
fn monospaced() -> Vec<String> {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSFont, NSFontManager, NSFontTraitMask};

    let Some(main) = MainThreadMarker::new() else {
        return Vec::new();
    };
    let manager = NSFontManager::sharedFontManager(main);
    let Some(names) = manager.availableFontNamesWithTraits(NSFontTraitMask::FixedPitchFontMask) else {
        return Vec::new();
    };
    let families = names
        .iter()
        .filter_map(|name| NSFont::fontWithName_size(&name, 0.0))
        .filter_map(|font| font.familyName())
        .map(|family| family.to_string());
    tidy(families)
}

#[cfg(not(target_os = "macos"))]
fn monospaced() -> Vec<String> {
    let Ok(out) = std::process::Command::new("fc-list")
        .args([":spacing=100", "family"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let families = text
        .lines()
        .flat_map(|line| line.split(','))
        .map(|s| s.trim().to_owned());
    tidy(families)
}

/// Each family once, sorted; the system's hidden ones (a leading dot) left out.
fn tidy(families: impl Iterator<Item = String>) -> Vec<String> {
    let mut all: Vec<String> = families
        .filter(|f| !f.starts_with('.') && !f.is_empty())
        .collect();
    all.sort_by_key(|f| f.to_lowercase());
    all.dedup();
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_family_once_sorted_without_hidden_ones() {
        let found = ["Menlo", ".SF NS Mono", "Courier", "Menlo", "andale Mono"].map(str::to_owned);
        assert_eq!(tidy(found.into_iter()), ["andale Mono", "Courier", "Menlo"]);
    }
}
