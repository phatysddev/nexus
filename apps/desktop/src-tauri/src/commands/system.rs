use super::*;
use nexus_core::storage::maintenance::{BackupResult, CacheClearResult, StorageBreakdown};
use serde::Serialize;
use tauri::{Emitter, Manager};
use tauri_plugin_opener::OpenerExt;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct QuickBarHandoffPayload {
    route: String,
    prompt: Option<String>,
    agent: Option<String>,
}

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

#[tauri::command]
pub fn hide_quickbar(app: AppHandle) -> Result<(), String> {
    if let Some(qb) = app.get_webview_window("quickbar") {
        qb.hide().map_err(err_str)?;
    }
    Ok(())
}

#[tauri::command]
pub fn handoff_to_main(
    app: AppHandle,
    route: String,
    prompt: Option<String>,
    agent: Option<String>,
) -> Result<(), String> {
    if let Some(qb) = app.get_webview_window("quickbar") {
        let _ = qb.hide();
    }
    if let Some(main_win) = app.get_webview_window("main") {
        let _ = main_win.unminimize();
        let _ = main_win.show();
        let _ = main_win.set_focus();
    }
    app.emit(
        "quickbar:handoff",
        QuickBarHandoffPayload {
            route,
            prompt,
            agent,
        },
    )
    .map_err(err_str)
}

#[tauri::command]
pub fn get_storage_breakdown(state: State<'_, AppState>) -> Result<StorageBreakdown, String> {
    state.0.get_storage_breakdown().map_err(ipc_error)
}

#[tauri::command]
pub fn create_backup(state: State<'_, AppState>) -> Result<BackupResult, String> {
    state.0.create_backup().map_err(ipc_error)
}

#[tauri::command]
pub fn clear_cache(state: State<'_, AppState>) -> Result<CacheClearResult, String> {
    state.0.clear_cache().map_err(ipc_error)
}

#[tauri::command]
pub fn get_system_info(state: State<'_, AppState>) -> Result<SystemInfo, String> {
    state.0.get_system_info().map_err(ipc_error)
}
