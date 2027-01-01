use super::*;
use nexus_core::bridge::RemoteRuntimeTestResult;
use nexus_core::config::{ExternalAdapterConfig, RuntimeConfig, SandboxConfig};
use nexus_core::domain::agent::ExternalAdapterKind;
use nexus_core::governance::limits::EmergencyStopReport;
use nexus_core::orchestrator::AdapterDetectionResult;
use nexus_core::services::{RemoteRuntimeSummary, SandboxStatusResponse, SaveRemoteRuntimeInput};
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
        .update_external_adapter_config(
            adapter,
            executable_path,
            extra_args,
            graceful_shutdown_secs,
        )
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
    app.opener()
        .open_path(&path_str, None::<&str>)
        .map_err(err_str)?;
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

#[tauri::command]
pub async fn get_sandbox_status(
    state: State<'_, AppState>,
) -> Result<SandboxStatusResponse, String> {
    state.0.get_sandbox_status().await.map_err(ipc_error)
}

#[tauri::command]
pub fn update_sandbox_settings(
    state: State<'_, AppState>,
    input: SandboxConfig,
) -> Result<SandboxConfig, String> {
    state.0.update_sandbox_settings(input).map_err(ipc_error)
}

#[tauri::command]
pub fn list_remote_runtimes(
    state: State<'_, AppState>,
) -> Result<Vec<RemoteRuntimeSummary>, String> {
    state.0.list_remote_runtimes().map_err(ipc_error)
}

#[tauri::command]
pub fn save_remote_runtime(
    state: State<'_, AppState>,
    input: SaveRemoteRuntimeInput,
) -> Result<RemoteRuntimeSummary, String> {
    state.0.save_remote_runtime(input).map_err(ipc_error)
}

#[tauri::command]
pub fn delete_remote_runtime(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.0.delete_remote_runtime(id).map_err(ipc_error)
}

#[tauri::command]
pub async fn test_remote_runtime(
    state: State<'_, AppState>,
    id: String,
) -> Result<RemoteRuntimeTestResult, String> {
    state.0.test_remote_runtime(id).await.map_err(ipc_error)
}
