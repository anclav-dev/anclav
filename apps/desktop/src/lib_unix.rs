mod runtime;
pub use runtime::{App, AppHandle, AppRuntime, Webview, WebviewWindow, WebviewWindowBuilder, Window};

#[cfg(feature = "headless-daemon")]
pub mod headless_daemon;

mod win_stub;
mod accounts;
mod activity;
mod agent_ssh;
mod app_log;
mod app_update;
mod app_update_install;
mod auto_update;
mod autostart;
mod bridge;
mod browser;
mod browser_addons;
mod browser_apps;
mod browser_attention;
mod browser_cookies;
mod browser_lease;
mod browser_logins;
mod browser_page;
mod browser_running;
mod browser_settings;
mod browser_shape;
mod browser_tabs;
mod browser_transfer;
mod browser_update;
mod browser_vault_paste;
mod browser_vps_install;
mod browser_window;
mod browser_ws;
mod bundle;
mod clipboard;
mod clipboard_files;
mod commands;
#[cfg(test)]
mod commands_tests;
mod computer_tools;
mod computer_tools_ask_alerts;
mod computer_tools_asks;
mod computer_tools_cache;
mod connect_progress;
mod core;
mod device_views;
mod diagnostics;
mod dialogs;
mod dir_picker;
#[cfg(test)]
mod display_tests;
mod endpoints;
mod entry;
mod entry_config;
mod error;
mod error_codes;
mod events;
mod exits;
mod external_app_icons;
mod external_apps;
mod files;
mod files_transfer;
mod folders;
mod follow;
mod harness_cache;
mod harness_updates;
mod harnesses;
mod host_build;
mod host_import;
mod host_pressure;
mod host_program;
mod idle_settings;
mod image_download;
mod integrations;
mod ip_quality;
mod journal;
mod local_image;
pub mod local_proxies;
mod machine_busy;
mod machine_projects;
mod machines;
mod macos_swipe;
mod mcp_clients;
#[cfg(target_os = "macos")]
mod menu;
mod notify;
mod off_main;
mod old_images;
mod overview;
mod panic_lock;
mod ports;
mod power;
mod privacy;
mod process_window;
mod processes;
mod profile_create;
mod profile_library_exit;
mod profile_rows;
mod profile_vault;
mod profiles;
mod project_review;
mod project_views;
mod projects;
mod provider_secret_copy;
mod proxies;
mod proxy_export;
mod proxy_views;
mod quit_guard;
mod reach;
mod ready;
mod recovery;
mod remote_sync;
mod secret_store;
mod server_poll;
mod server_route;
mod servers;
mod servers_autostart;
mod servers_key;
mod servers_wg;
mod settings;
mod snapshots;
mod ssh_exit;
mod ssh_exit_files;
mod ssh_key_picks;
mod start_resources;
mod telemetry;
mod telemetry_redact;
mod templates;
mod terminal;
mod terminal_activity;
mod terminal_app;
mod terminal_greeting;
mod terminal_past;
mod terminal_screen;
mod terminal_script;
mod terminal_settings;
mod terminal_window;
mod terminate;
#[cfg(any(debug_assertions, feature = "test-hooks"))]
mod test_hooks;
#[cfg(target_os = "macos")]
mod throttle;
mod transfer;
mod transfer_views;
#[cfg(feature = "desktop-ui")]
mod tray;
#[cfg(not(feature = "desktop-ui"))]
#[path = "tray_headless.rs"]
mod tray;
#[cfg(feature = "desktop-ui")]
mod tray_icon;
#[cfg(all(target_os = "linux", feature = "desktop-ui"))]
mod tray_menu;
#[cfg(all(target_os = "macos", feature = "desktop-ui"))]
mod tray_panel;
#[cfg(feature = "desktop-ui")]
mod tray_popover;
#[cfg(feature = "desktop-ui")]
mod tray_window;
mod ui_settings;
mod usage;
mod views;
#[cfg(target_os = "macos")]
mod watch;
#[cfg(target_os = "macos")]
mod watched;
mod window;
mod wireguard_paste;

#[cfg(feature = "desktop-ui")]
use tauri::{Manager, RunEvent};

use crate::bridge::Bridges;
use crate::core::Core;
use crate::error::Code;
use crate::machines::Machines;
use crate::projects::Chosen;

/// What every command shares.
#[derive(Debug)]
pub struct Shared {
    core: Core,
    machines: Machines,
    terminals: Bridges,
    /// Per-profile cooldown state for built-in terminal idle activity touches.
    terminal_activity: terminal_activity::TerminalActivity,
    /// The profiles' shells: where each is shown, and its output's recent past.
    screens: terminal_screen::Screens,
    terminal_windows: terminal_window::TerminalWindows,
    /// The size and place of the profiles' process windows.
    process_windows: process_window::ProcessWindows,
    /// Screens of the profiles' browsers shown in their windows.
    views: Bridges,
    /// Refcounted browser viewer leases shared across WS and channel view streams.
    viewer_leases: browser_lease::ViewerLeases,
    browsers: browser_window::BrowserWindows,
    /// Folders picked for new projects, until they are added.
    chosen: Chosen,
    usage: usage::UsageMeter,
    /// On-demand host RAM, CPU, and disk pressure monitor with hysteresis.
    pressure: host_pressure::PressureTracker,
    /// Transfers of the machines' files under way, and files picked to upload.
    transfers: files_transfer::Transfers,
    /// Whether each profile's exit lets its agents through, as last checked.
    reaches: reach::Reaches,
    /// What the last automatic harness updates could not do.
    harness_updates: harness_updates::UpdateFailures,
    /// The machines' processes watched by the page.
    processes: processes::Watches,
    /// The guest image's download (ADR 0027).
    image_downloads: image_download::ImageDownloads,
    /// Upstream Camoufox browser update download state.
    browser_updates: browser_update::BrowserUpdates,
    /// The menu bar window.
    tray: tray::TrayState,
    /// Inspected browser extension packages waiting for install confirmation.
    pending_addons: browser_addons::PendingAddons,
    /// Previewed cookie imports and prepared live cookie exports kept in host memory.
    pending_cookies: browser_cookies::PendingCookies,
    /// Per-server reboot auto-start deduplication state (ADR 0019, Phase 6).
    server_autostarts: servers_autostart::ServerAutoStarts,
    pending_server_wg: servers_wg::PendingServerWg,
    /// Staged browser session transfers arriving from `anclav native-host`.
    pending_transfers: transfer::PendingTransfers,
    /// Native open/save paths chosen for encrypted `.anclav` profile bundles.
    bundle_paths: bundle::BundlePaths,
    /// In-app desktop update download and staged bundle verification state.
    app_updates: app_update_install::AppUpdates,
    /// Rate-limited native OS notifications (crashes, exit drops, idle grace, low battery).
    notifier: notify::Notifier,
    /// Laptop battery / AC power monitor for local machine idle & low-battery protection.
    power: power::PowerMonitor,
    /// Lazy computer-tool discovery cache and per-session grants (ADR 0038).
    computer_tools: computer_tools::ToolsCache,
}

impl Shared {
    fn new(core: Core) -> Self {
        Self {
            core,
            machines: Machines::default(),
            terminals: Bridges::new(Code::TerminalEnded),
            terminal_activity: terminal_activity::TerminalActivity::default(),
            screens: terminal_screen::Screens::default(),
            terminal_windows: terminal_window::TerminalWindows::default(),
            process_windows: process_window::ProcessWindows::default(),
            views: Bridges::new(Code::ViewClosed),
            viewer_leases: browser_lease::ViewerLeases::default(),
            browsers: browser_window::BrowserWindows::default(),
            chosen: Chosen::default(),
            usage: usage::UsageMeter::default(),
            pressure: host_pressure::PressureTracker::default(),
            transfers: files_transfer::Transfers::default(),
            reaches: reach::Reaches::default(),
            harness_updates: harness_updates::UpdateFailures::default(),
            processes: processes::Watches::default(),
            tray: tray::TrayState::default(),
            image_downloads: image_download::ImageDownloads::default(),
            browser_updates: browser_update::BrowserUpdates::default(),
            pending_addons: browser_addons::PendingAddons::default(),
            pending_cookies: browser_cookies::PendingCookies::default(),
            server_autostarts: servers_autostart::ServerAutoStarts::default(),
            pending_server_wg: servers_wg::PendingServerWg::default(),
            pending_transfers: transfer::PendingTransfers::default(),
            bundle_paths: bundle::BundlePaths::default(),
            app_updates: app_update_install::AppUpdates::default(),
            notifier: notify::Notifier::default(),
            power: power::PowerMonitor::default(),
            computer_tools: computer_tools::ToolsCache::default(),
        }
    }
}

/// The window, and what runs beside it from the start: following the machines,
/// removing old images, quitting on a signal.
#[cfg(feature = "desktop-ui")]
fn setup(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    window::build_main(app.handle())?;
    macos_swipe::install(app.handle());
    #[cfg(any(debug_assertions, feature = "test-hooks"))]
    test_hooks::setup(app.handle());
    follow::start(app.handle().clone());
    usage::start_sampler(app.handle().clone());
    power::PowerMonitor::start(app.handle().clone());
    harness_updates::start_sweep(app.handle().clone());
    auto_update::start_sweep(app.handle().clone());
    telemetry::spawn_heartbeat_loop(app.handle().clone());
    remote_sync::start(app.handle().clone());
    old_images::tidy_soon(app.handle().clone());
    clipboard_files::sweep_stale_paste_dirs_soon();
    host_build::sweep_stale_places_soon(app.state::<Shared>().core.layout.home().to_path_buf());
    integrations::refresh_soon(app.handle().clone());
    settings::prune_logs_soon(app.handle().clone());
    terminate::quit_on_terminate(app.handle());
    let menu_bar_icon = app
        .state::<Shared>()
        .core
        .settings()
        .is_ok_and(|s| s.menu_bar_icon);
    if let Err(e) = tray::apply(app.handle(), menu_bar_icon) {
        eprintln!("anclav: the menu bar icon: {e}");
    }
    Ok(())
}

/// Opens the main window and serves the UI's commands until it closes. Machines
/// keep running when the app quits; its terminals end.
#[cfg(feature = "desktop-ui")]
pub fn run() -> tauri::Result<()> {
    let core = Core::from_env()?;
    // SSH exits kept from before an exit named its server name it now, once
    // (best effort: a start finds an unnamed one by itself too).
    let _ = anclav_store_fs::run_once(&core.layout, anclav_app::SSH_EXIT_SERVERS_CHANGE, || {
        core.servers().link_ssh_exits().map(|_| ())
    });
    let builder = tauri::Builder::default()
        .manage(Shared::new(core))
        .setup(setup)
        .on_page_load(|webview, payload| {
            if webview.label() == window::MAIN {
                match payload.event() {
                    tauri::webview::PageLoadEvent::Started => quit_guard::set_main_loaded(false),
                    tauri::webview::PageLoadEvent::Finished => quit_guard::set_main_loaded(true),
                }
            }
        })
        .on_window_event(window::on_window_event)
        .invoke_handler(commands::handler());
    #[cfg(target_os = "macos")]
    let builder = builder
        .plugin(tauri_nspanel::init())
        .activate_ignoring_other_apps(!window::test_copy())
        .menu(menu::build)
        .on_menu_event(menu::on_menu_event);
    let app = builder.build(tauri::generate_context!())?;
    app.run(|app, event| match event {
        #[cfg(target_os = "macos")]
        RunEvent::Reopen {
            has_visible_windows, ..
        } if !has_visible_windows => {
            quit_guard::focus_main(app);
        }
        // Intercept unapproved quits (⌘Q, Dock Quit, OS quit) via the modal;
        // approved quits wait for closing browsers or in-flight VM stop off the window's thread.
        RunEvent::ExitRequested { code: None, api, .. } => match quit_guard::exit_disposition(
            tray::is_stopping_all(app),
            quit_guard::is_approved() || window::test_copy() || !quit_guard::is_main_loaded(),
            app.get_webview_window(window::MAIN).is_some(),
        ) {
            quit_guard::ExitDisposition::PreventForStop => api.prevent_exit(),
            quit_guard::ExitDisposition::PromptUser => {
                api.prevent_exit();
                quit_guard::request_quit(app);
            }
            quit_guard::ExitDisposition::Proceed => {
                if browser_window::hold_exit(app) {
                    api.prevent_exit();
                }
            }
        },
        RunEvent::Exit => {
            macos_swipe::uninstall();
            let shared = app.state::<Shared>();
            shared.core.runtime.server().stop_all_bridges();
            shared.core.runtime.server().stop_all_sync();
            shared
                .core
                .detach_idle_local_containers(|id| shared.machines.doing(id.as_str()).is_some());
            shared.terminals.close_all();
            shared.views.close_all();
            shared.transfers.clear_picked();
        }
        _ => {}
    });
    Ok(())
}
