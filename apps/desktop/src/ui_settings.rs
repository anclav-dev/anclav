//! The page's own settings, kept by the core with the rest (`settings.json` in the
//! data directory): the interface language and the shortcuts the person rebound.
//! In the browser's storage they would be shared by every data directory, test
//! copies included, and lost with the web data. The page reads them before its
//! first render.

use std::collections::BTreeMap;

use anclav_store_fs::{Language, UI_SIZE_MAX, UI_SIZE_MIN};
use serde::Serialize;
use tauri::Emitter;
use crate::AppHandle;

use crate::error::{CommandError, CommandResult};
use crate::off_main;

/// More rebound shortcuts than the app has actions are not kept.
const KEYBINDINGS_MAX: usize = 64;
/// An action's id or a shortcut longer than this is not one.
const KEYBINDING_TEXT_MAX: usize = 64;

/// Every window hears interface font size updates immediately.
pub const UI_SIZE_CHANGED_EVENT: &str = "ui-size";
/// The interface language changed: a page kept between uses (the menu bar
/// window's) reloads to read its strings anew; the page that changed it
/// reloads by itself.
pub const LANGUAGE_CHANGED_EVENT: &str = "language";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiSettingsView {
    /// None: English, not picked.
    pub language: Option<Language>,
    pub keybindings: BTreeMap<String, String>,
    /// Root interface font size in pixels (`14..=20`, default `17`).
    pub ui_size: u8,
}

#[tauri::command]
pub async fn ui_settings(app: AppHandle) -> CommandResult<UiSettingsView> {
    off_main::run(app, |_, shared| {
        let s = shared.core.settings()?;
        Ok(UiSettingsView {
            language: s.language,
            keybindings: s.keybindings,
            ui_size: s.ui_size,
        })
    })
    .await
}

#[tauri::command]
pub async fn set_language(app: AppHandle, language: Language) -> CommandResult<()> {
    off_main::run(app, move |app, shared| {
        shared.core.settings.update(|s| s.language = Some(language))?;
        #[cfg(all(target_os = "linux", feature = "desktop-ui"))]
        crate::tray_menu::relabel(app);
        let _ = app.emit(LANGUAGE_CHANGED_EVENT, ());
        Ok(())
    })
    .await
}

/// Replaces the rebound shortcuts; an empty map puts every default back.
#[tauri::command]
pub async fn set_keybindings(app: AppHandle, keybindings: BTreeMap<String, String>) -> CommandResult<()> {
    check(&keybindings)?;
    off_main::run(app, move |app, shared| {
        shared.core.settings.update(|s| s.keybindings = keybindings)?;
        // The menu shows and takes the new keys.
        #[cfg(target_os = "macos")]
        crate::menu::refresh(app);
        #[cfg(not(target_os = "macos"))]
        let _ = app;
        Ok(())
    })
    .await
}

/// The page shows profile `id` (none: no profile): the menu's «Profile
/// Settings…» is for it, and disabled without one.
#[tauri::command]
pub fn set_shown_profile(id: Option<String>) {
    #[cfg(target_os = "macos")]
    crate::menu::set_shown_profile(id);
    #[cfg(not(target_os = "macos"))]
    let _ = id;
}

/// Persists the root interface font size (`14..=20` px) and notifies every window.
#[tauri::command]
pub async fn set_ui_size(app: AppHandle, ui_size: u8) -> CommandResult<u8> {
    check_ui_size(ui_size)?;
    off_main::run(app, move |app, shared| {
        let s = shared.core.settings.update(|s| s.ui_size = ui_size)?;
        let _ = app.emit(UI_SIZE_CHANGED_EVENT, s.ui_size);
        Ok(s.ui_size)
    })
    .await
}

fn check_ui_size(ui_size: u8) -> CommandResult<()> {
    if (UI_SIZE_MIN..=UI_SIZE_MAX).contains(&ui_size) {
        Ok(())
    } else {
        Err(CommandError::internal("interface size out of range"))
    }
}

/// The page sends what it knows; anything else is a bug of the page, kept out
/// of the person's settings.
fn check(keybindings: &BTreeMap<String, String>) -> CommandResult<()> {
    let plain = |s: &str| !s.is_empty() && s.len() <= KEYBINDING_TEXT_MAX && !s.chars().any(char::is_control);
    if keybindings.len() <= KEYBINDINGS_MAX && keybindings.iter().all(|(id, keys)| plain(id) && plain(keys)) {
        Ok(())
    } else {
        Err(CommandError::internal("not keyboard shortcuts"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_shortcuts_are_kept() {
        let one = BTreeMap::from([("sidebar.toggle".to_owned(), "mod+shift+b".to_owned())]);
        assert!(check(&one).is_ok());
        assert!(check(&BTreeMap::new()).is_ok());
        let junk = BTreeMap::from([("x".to_owned(), "a\nb".to_owned())]);
        assert!(check(&junk).is_err());
        let many: BTreeMap<String, String> = (0..=KEYBINDINGS_MAX)
            .map(|i| (format!("a{i}"), "k".to_owned()))
            .collect();
        assert!(check(&many).is_err());
    }

    #[test]
    fn ui_settings_accepts_all_six_languages_and_rejects_unknown() {
        for (lang, code) in [
            (Language::En, "en"),
            (Language::Ru, "ru"),
            (Language::Zh, "zh"),
            (Language::Ja, "ja"),
            (Language::Ko, "ko"),
            (Language::Es, "es"),
        ] {
            let parsed: Language = serde_json::from_value(serde_json::json!(code)).unwrap();
            assert_eq!(parsed, lang);
            let view = UiSettingsView {
                language: Some(parsed),
                keybindings: BTreeMap::new(),
                ui_size: anclav_store_fs::DEFAULT_UI_SIZE,
            };
            let json = serde_json::to_value(view).unwrap();
            assert_eq!(json["language"], code);
            assert_eq!(json["uiSize"], anclav_store_fs::DEFAULT_UI_SIZE);
        }

        for bad in ["", "fr", "EN", "zh-CN"] {
            assert!(
                serde_json::from_value::<Language>(serde_json::json!(bad)).is_err(),
                "set_language IPC must reject {bad:?}"
            );
        }
    }

    #[test]
    fn ui_size_validation_accepts_range_and_rejects_outliers() {
        for valid in UI_SIZE_MIN..=UI_SIZE_MAX {
            assert!(check_ui_size(valid).is_ok(), "size {valid} should be valid");
        }
        for bad in [0, 12, 13, 21, 32, 255] {
            assert!(check_ui_size(bad).is_err(), "size {bad} should be rejected");
        }
    }
}
