use super::*;
use nexus_core::domain::agent::{ExternalAdapterKind, ReferenceImageEntry, ReferencePrivacyTier};
use nexus_core::domain::project::WorkspaceAccess;
use nexus_core::orchestrator::{
    AdapterConnectionTestResult, AdapterDetectionResult, SandboxValidationResult,
};
use nexus_core::services::UploadReferenceImageInput;

#[tauri::command]
pub async fn preview_agent_route(
    state: State<'_, AppState>,
    prompt: String,
    local_only: Option<bool>,
    input: Option<SaveAgentInput>,
) -> Result<nexus_core::services::RoutingDecision, String> {
    let local_only = local_only.unwrap_or(false);
    match input {
        Some(input) => {
            state
                .0
                .preview_studio_route(&prompt, input, local_only)
                .await
        }
        None => state.0.preview_agent_route(&prompt, local_only).await,
    }
    .map_err(ipc_error)
}

#[tauri::command]
pub async fn reindex_agent_routing(
    state: State<'_, AppState>,
) -> Result<nexus_core::services::AgentReindexReport, String> {
    state.0.reindex_agents(false).await.map_err(ipc_error)
}

#[tauri::command]
pub fn get_auto_routing(
    state: State<'_, AppState>,
) -> Result<nexus_core::config::AutoRoutingConfig, String> {
    state.0.auto_routing_settings().map_err(ipc_error)
}

#[tauri::command]
pub fn update_auto_routing(
    state: State<'_, AppState>,
    input: nexus_core::config::AutoRoutingConfig,
) -> Result<nexus_core::config::AutoRoutingConfig, String> {
    state
        .0
        .update_auto_routing_settings(input)
        .map_err(ipc_error)
}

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
pub fn delete_agent(state: State<'_, AppState>, name: String) -> Result<(), String> {
    state.0.delete_agent(&name).map_err(ipc_error)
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

#[tauri::command]
pub fn upload_agent_reference_image(
    state: State<'_, AppState>,
    auth: State<'_, crate::fs_auth::AuthorizedPaths>,
    mut input: UploadReferenceImageInput,
    selection_token: Option<String>,
    stage_only: Option<bool>,
) -> Result<ReferenceImageEntry, String> {
    if let Some(raw_src) = input
        .source_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let allowed = [state.0.assets_dir()];
        let verified = crate::fs_auth::authorize_path(
            &state.0,
            &auth,
            raw_src,
            &allowed,
            selection_token.as_deref(),
            crate::fs_auth::SelectionKind::Image,
        )?;
        input.source_path = Some(verified.display().to_string());
    }
    state
        .0
        .store_agent_reference_image(input, !stage_only.unwrap_or(false))
        .map_err(ipc_error)
}

#[tauri::command]
pub fn delete_agent_reference_image(
    state: State<'_, AppState>,
    agent_id: String,
    ref_id: String,
) -> Result<(), String> {
    state
        .0
        .delete_agent_reference_image(agent_id, ref_id)
        .map_err(ipc_error)
}

#[tauri::command]
pub fn update_reference_privacy_tier(
    state: State<'_, AppState>,
    agent_id: String,
    ref_id: String,
    privacy_tier: ReferencePrivacyTier,
) -> Result<ReferenceImageEntry, String> {
    state
        .0
        .update_reference_privacy_tier(agent_id, ref_id, privacy_tier)
        .map_err(ipc_error)
}

use nexus_core::services::agent_drafter::{
    AgentDraftSuggestion, DraftAgentRequest, NativePromptResult, NativePromptTest,
};

#[tauri::command]
pub async fn draft_agent_from_prompt(
    state: State<'_, AppState>,
    input: DraftAgentRequest,
) -> Result<AgentDraftSuggestion, String> {
    state
        .0
        .draft_agent_from_prompt(input)
        .await
        .map_err(ipc_error)
}

#[tauri::command]
pub fn preview_agent_markdown(
    state: State<'_, AppState>,
    input: SaveAgentInput,
) -> Result<String, String> {
    state.0.preview_agent_markdown(input).map_err(ipc_error)
}

#[tauri::command]
pub async fn preview_studio_route(
    state: State<'_, AppState>,
    prompt: String,
    input: SaveAgentInput,
    local_only: Option<bool>,
) -> Result<nexus_core::services::RoutingDecision, String> {
    state
        .0
        .preview_studio_route(&prompt, input, local_only.unwrap_or(false))
        .await
        .map_err(ipc_error)
}

#[tauri::command]
pub async fn test_studio_native(
    state: State<'_, AppState>,
    input: NativePromptTest,
) -> Result<NativePromptResult, String> {
    state.0.test_studio_native(input).await.map_err(ipc_error)
}

#[tauri::command]
pub fn preview_agent_reference_image(
    state: State<'_, AppState>,
    relative_path: String,
) -> Result<String, String> {
    state
        .0
        .preview_agent_reference_image(&relative_path)
        .map_err(ipc_error)
}

#[tauri::command]
pub async fn test_studio_external(
    state: State<'_, AppState>,
    project_id: String,
    input: SaveAgentInput,
) -> Result<SandboxValidationResult, String> {
    state
        .0
        .test_studio_external(&project_id, input)
        .await
        .map_err(ipc_error)
}
