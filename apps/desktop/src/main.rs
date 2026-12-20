#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> tauri::Result<()> {
    #[cfg(unix)]
    anclav_vmm_protocol::disable_core_dumps();
    anclav_desktop::run()
}
