//! Dual Tauri runtime aliases so the exact same 300+ commands compile both for
//! the native desktop UI (`tauri::Wry`) and for the headless WSL2 engine daemon
//! (`tauri::test::MockRuntime`, with zero GTK/WebKit/X11 dependencies).

#[cfg(feature = "headless-daemon")]
pub type AppRuntime = tauri::test::MockRuntime;
#[cfg(not(feature = "headless-daemon"))]
pub type AppRuntime = tauri::Wry;

pub type AppHandle = tauri::AppHandle<AppRuntime>;
pub type WebviewWindow = tauri::WebviewWindow<AppRuntime>;
pub type WebviewWindowBuilder<'a, M> = tauri::WebviewWindowBuilder<'a, AppRuntime, M>;
pub type Window = tauri::Window<AppRuntime>;
pub type Webview = tauri::Webview<AppRuntime>;
pub type App = tauri::App<AppRuntime>;
