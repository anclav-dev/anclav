//! Anclav desktop application root.
//!
//! - On macOS & Linux (`unix`): full native desktop app (`Wry`) and headless
//!   WSL2 engine daemon (`MockRuntime`, `--features headless-daemon`).
//! - On Windows (`target_os = "windows"`): thin `WebView2` shell forwarding core
//!   commands to `anclav-daemon --stdio` inside WSL2 `anclav-engine`.
#![allow(
    clippy::needless_pass_by_value,
    reason = "Tauri hands commands their arguments as owned values"
)]
#![cfg_attr(
    all(feature = "headless-daemon", not(feature = "desktop-ui")),
    allow(dead_code)
)]

#[cfg(unix)]
include!("lib_unix.rs");

#[cfg(target_os = "windows")]
mod win_app;

#[cfg(target_os = "windows")]
pub use win_app::run;
