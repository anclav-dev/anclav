//! Linux: the menu bar icon's own menu. A Linux tray (`StatusNotifierItem` /
//! `AppIndicator`) reports no click on the icon, it only shows the icon's menu;
//! so there the icon carries the app's few actions as a native menu in place
//! of the window macOS opens under it (`tray.rs`).

use anclav_store_fs::Language;
use tauri::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tauri::Manager;
use crate::{AppHandle, AppRuntime as Wry};

use crate::Shared;

const TOOL_ASK: &str = "tray-tool-ask";
const OPEN: &str = "tray-open";
const SETTINGS: &str = "tray-settings";
const QUIT: &str = "tray-quit";
const QUIT_STOPPING: &str = "tray-quit-stopping";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Open,
    Settings,
    Quit { stop_machines: bool },
}

fn action(id: &str) -> Option<Action> {
    match id {
        TOOL_ASK | OPEN => Some(Action::Open),
        SETTINGS => Some(Action::Settings),
        QUIT => Some(Action::Quit { stop_machines: false }),
        QUIT_STOPPING => Some(Action::Quit { stop_machines: true }),
        _ => None,
    }
}

/// The items' words in the person's interface language, as the macOS window
/// says them: open, settings, quit, quit and stop machines.
fn words(language: Language) -> [&'static str; 4] {
    match language {
        Language::En => ["Open anclav", "Settings", "Quit", "Quit & stop machines"],
        Language::Ru => [
            "Открыть anclav",
            "Настройки",
            "Выйти",
            "Выйти и остановить машины",
        ],
        Language::Es => ["Abrir anclav", "Ajustes", "Salir", "Salir y detener máquinas"],
        Language::Zh => ["打开 anclav", "设置", "退出", "退出并停止虚拟机"],
        Language::Ja => ["anclav を開く", "設定", "終了", "マシンを停止して終了"],
        Language::Ko => ["anclav 열기", "설정", "종료", "머신 중지 후 종료"],
    }
}

fn pending_ask_label(language: Language) -> &'static str {
    match language {
        Language::En => "Tool request waiting — Open",
        Language::Ru => "Ожидает запрос инструмента — Открыть",
        Language::Es => "Solicitud de herramienta pendiente — Abrir",
        Language::Zh => "有待处理的工具请求 — 打开",
        Language::Ja => "ツールリクエスト待機中 — 開く",
        Language::Ko => "도구 요청 대기 중 — 열기",
    }
}

pub fn build(app: &AppHandle, pending_asks: usize) -> tauri::Result<Menu<Wry>> {
    let language = app
        .state::<Shared>()
        .core
        .settings()
        .ok()
        .and_then(|s| s.language)
        .unwrap_or(Language::En);
    let [open, settings, quit, quit_stopping] = words(language);
    let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
    let open_item = item(OPEN, open)?;
    let settings_item = item(SETTINGS, settings)?;
    let sep_bottom = PredefinedMenuItem::separator(app)?;
    let quit_item = item(QUIT, quit)?;
    let quit_stopping_item = item(QUIT_STOPPING, quit_stopping)?;
    if pending_asks > 0 {
        let ask_item = item(TOOL_ASK, pending_ask_label(language))?;
        let sep_top = PredefinedMenuItem::separator(app)?;
        Menu::with_items(
            app,
            &[
                &ask_item,
                &sep_top,
                &open_item,
                &settings_item,
                &sep_bottom,
                &quit_item,
                &quit_stopping_item,
            ],
        )
    } else {
        Menu::with_items(
            app,
            &[
                &open_item,
                &settings_item,
                &sep_bottom,
                &quit_item,
                &quit_stopping_item,
            ],
        )
    }
}

/// After the interface language changed: a Linux tray's menu cannot be
/// replaced, so a shown icon is made again with the new words.
pub fn relabel(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if handle
            .state::<Shared>()
            .core
            .settings()
            .is_ok_and(|s| s.menu_bar_icon)
        {
            let _ = crate::tray::apply(&handle, false);
            if let Err(e) = crate::tray::apply(&handle, true) {
                eprintln!("anclav: the menu bar icon: {e}");
            }
        }
    });
}

/// The same actions as the window's buttons on macOS.
pub fn on_event(app: &AppHandle, event: MenuEvent) {
    match action(event.id().as_ref()) {
        Some(Action::Open) => crate::tray::tray_open_main(app.clone()),
        Some(Action::Settings) => crate::tray::tray_open_settings(app.clone()),
        Some(Action::Quit { stop_machines }) => crate::tray::tray_quit(app.clone(), Some(stop_machines)),
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_item_does_one_of_the_tray_window_s_actions_and_nothing_else_matches() {
        assert_eq!(action(TOOL_ASK), Some(Action::Open));
        assert_eq!(action(OPEN), Some(Action::Open));
        assert_eq!(action(SETTINGS), Some(Action::Settings));
        assert_eq!(action(QUIT), Some(Action::Quit { stop_machines: false }));
        assert_eq!(action(QUIT_STOPPING), Some(Action::Quit { stop_machines: true }));
        assert_eq!(
            action("close-pane"),
            None,
            "the app menu's own items stay its own"
        );
    }

    #[test]
    fn every_language_has_its_own_words() {
        let all = [
            Language::En,
            Language::Ru,
            Language::Es,
            Language::Zh,
            Language::Ja,
            Language::Ko,
        ];
        let mut seen = std::collections::BTreeSet::new();
        let mut seen_ask = std::collections::BTreeSet::new();
        for language in all {
            let w = words(language);
            assert!(w.iter().all(|s| !s.is_empty()));
            assert!(seen.insert(w[2]), "{language:?} reuses another's words");
            let ask = pending_ask_label(language);
            assert!(!ask.is_empty());
            assert!(seen_ask.insert(ask), "{language:?} reuses another's ask label");
        }
    }
}
