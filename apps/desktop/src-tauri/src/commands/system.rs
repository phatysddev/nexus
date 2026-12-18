use super::*;
use tauri_plugin_opener::OpenerExt;
#[tauri::command]
pub fn core_version() -> String {
    nexus_core::version().to_string()
}

#[tauri::command]
pub fn get_config_dir(state: State<'_, AppState>) -> String {
    state.0.paths().root().display().to_string()
}

#[tauri::command]
pub fn open_config_dir(app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    let dir = state.0.paths().root().to_string_lossy().into_owned();
    app.opener()
        .open_path(&dir, None::<&str>)
        .map_err(err_str)?;
    Ok(dir)
}

#[tauri::command]
pub fn reveal_artifact(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<(), String> {
    let target = state.0.artifact_path(path).map_err(ipc_error)?;
    app.opener().reveal_item_in_dir(&target).map_err(err_str)
}
