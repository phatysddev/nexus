use super::*;
use nexus_core::config::{ExternalAdapterConfig, RuntimeConfig};
use nexus_core::domain::agent::ExternalAdapterKind;
use nexus_core::governance::limits::EmergencyStopReport;
use nexus_core::orchestrator::AdapterDetectionResult;
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_opener::OpenerExt;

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
pub async fn run_adapter_preflight(
    state: State<'_, AppState>,
    adapter: Option<ExternalAdapterKind>,
    executable_path: Option<String>,
    synthetic: Option<bool>,
) -> Result<Vec<AdapterDetectionResult>, String> {
    state
        .0
        .run_adapter_preflight(adapter, executable_path, synthetic.unwrap_or(false))
        .await
        .map_err(ipc_error)
}

#[tauri::command]
pub fn update_external_adapter_config(
    state: State<'_, AppState>,
    adapter: ExternalAdapterKind,
    executable_path: Option<String>,
    extra_args: Vec<String>,
    graceful_shutdown_secs: Option<u64>,
) -> Result<ExternalAdapterConfig, String> {
    state
        .0
        .update_external_adapter_config(adapter, executable_path, extra_args, graceful_shutdown_secs)
        .map_err(ipc_error)
}

#[tauri::command]
pub fn open_run_log(
    app: AppHandle,
    state: State<'_, AppState>,
    run_id: String,
) -> Result<String, String> {
    let target = state.0.get_run_log_path(&run_id).map_err(ipc_error)?;
    let path_str = target.to_string_lossy().into_owned();
    app.opener().open_path(&path_str, None::<&str>).map_err(err_str)?;
    Ok(path_str)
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
