//! Thin Tauri 2 shell. All business logic lives in `nexus-core`.

/// Returns the `nexus-core` version (proves the crate is wired in).
#[tauri::command]
fn core_version() -> String {
    nexus_core::version().to_string()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if let Err(err) = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![core_version])
        .run(tauri::generate_context!())
    {
        eprintln!("error while running NEXUS: {err}");
        std::process::exit(1);
    }
}
