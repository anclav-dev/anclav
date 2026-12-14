fn main() -> tauri::Result<()> {
    anclav_vmm_protocol::disable_core_dumps();
    anclav_desktop::run()
}
