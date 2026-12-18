use super::*;
use nexus_core::config::RuntimeConfig;
use nexus_core::governance::limits::EmergencyStopReport;
use tauri_plugin_autostart::ManagerExt;

#[tauri::command]
pub fn get_runtime_status(state: State<'_, AppState>) -> Result<RuntimeStatus, String> {
    state.0.get_runtime_status().map_err(ipc_error)
}

#[tauri::command]
pub fn get_runtime_logs(
    state: State<'_, AppState>,
    filter: Option<String>,
) -> Result<Vec<RuntimeLogEntry>, String> {
    state.0.get_runtime_logs(filter).map_err(ipc_error)
}

#[tauri::command]
pub fn emergency_stop_all(state: State<'_, AppState>) -> Result<EmergencyStopReport, String> {
    state.0.emergency_stop_all().map_err(ipc_error)
}

#[tauri::command]
pub async fn restart_bridge(state: State<'_, AppState>) -> Result<RuntimeStatus, String> {
    state.0.restart_bridge().await.map_err(ipc_error)
}

#[tauri::command]
pub async fn update_runtime_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    input: RuntimeConfig,
) -> Result<RuntimeConfig, String> {
    let saved = state
        .0
        .update_runtime_settings(input)
        .await
        .map_err(ipc_error)?;

    let autolaunch = app.autolaunch();
    let res = if saved.start_at_login {
        autolaunch.enable()
    } else {
        autolaunch.disable()
    };
    if let Err(err) = res {
        tracing::warn!(error = %err_str(err), "failed to update OS autostart state");
    }

    Ok(saved)
}
