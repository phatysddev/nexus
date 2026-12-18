use super::*;
use nexus_core::domain::agent::ExternalAdapterKind;
use nexus_core::domain::project::WorkspaceAccess;
use nexus_core::orchestrator::{
    AdapterConnectionTestResult, AdapterDetectionResult, SandboxValidationResult,
};

#[tauri::command]
pub fn list_agents(state: State<'_, AppState>) -> Result<Vec<AgentSummary>, String> {
    state.0.list_agents().map_err(ipc_error)
}

#[tauri::command]
pub fn save_agent(
    state: State<'_, AppState>,
    input: SaveAgentInput,
) -> Result<AgentSummary, String> {
    state.0.save_agent(input).map_err(ipc_error)
}

#[tauri::command]
pub async fn detect_external_adapter(
    state: State<'_, AppState>,
    adapter: ExternalAdapterKind,
    executable_path: Option<String>,
    synthetic: Option<bool>,
) -> Result<AdapterDetectionResult, String> {
    state
        .0
        .detect_external_adapter(adapter, executable_path, synthetic.unwrap_or(false))
        .await
        .map_err(ipc_error)
}

#[tauri::command]
pub async fn test_external_adapter(
    state: State<'_, AppState>,
    adapter: ExternalAdapterKind,
    executable_path: Option<String>,
    synthetic: Option<bool>,
) -> Result<AdapterConnectionTestResult, String> {
    state
        .0
        .test_external_adapter(adapter, executable_path, synthetic.unwrap_or(false))
        .await
        .map_err(ipc_error)
}

#[tauri::command]
pub async fn validate_external_sandbox(
    state: State<'_, AppState>,
    adapter: ExternalAdapterKind,
    workspace_path: Option<String>,
    workspace_access: Option<WorkspaceAccess>,
    executable_path: Option<String>,
    synthetic: Option<bool>,
) -> Result<SandboxValidationResult, String> {
    state
        .0
        .validate_external_sandbox(
            adapter,
            workspace_path,
            workspace_access,
            executable_path,
            synthetic.unwrap_or(false),
        )
        .await
        .map_err(ipc_error)
}
