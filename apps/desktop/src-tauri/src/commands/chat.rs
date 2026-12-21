use super::*;
use nexus_core::services::{GenerateVariantsInput, GenerateVariantsOutput};
use nexus_core::storage::artifact_repo::ArtifactRecord;

#[tauri::command]
pub async fn chat(state: State<'_, AppState>, input: ChatInput) -> Result<ChatOutput, String> {
    state.0.chat(input).await.map_err(ipc_error)
}
#[tauri::command]
pub async fn run_generative_agent(
    state: State<'_, AppState>,
    input: RunGenerativeAgentInput,
) -> Result<AgentRunOutput, String> {
    state.0.run_generative_agent(input).await.map_err(ipc_error)
}
#[tauri::command]
pub async fn run_agent(
    state: State<'_, AppState>,
    input: RunAgentInput,
) -> Result<AgentRunOutput, String> {
    state.0.run_agent(input).await.map_err(ipc_error)
}
#[tauri::command]
pub fn list_artifacts(
    state: State<'_, AppState>,
    agent_id: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<ArtifactRecord>, String> {
    state.0.list_artifacts(agent_id, limit).map_err(ipc_error)
}
#[tauri::command]
pub async fn generate_asset_variants(
    state: State<'_, AppState>,
    auth: State<'_, crate::fs_auth::AuthorizedPaths>,
    mut input: GenerateVariantsInput,
    selection_tokens: Option<Vec<String>>,
) -> Result<GenerateVariantsOutput, String> {
    let allowed = [state.0.assets_dir(), state.0.artifacts_dir()];
    let mut verified_paths = Vec::with_capacity(input.reference_paths.len());
    for (idx, raw) in input.reference_paths.iter().enumerate() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let tok = selection_tokens
            .as_ref()
            .and_then(|v| v.get(idx))
            .map(String::as_str);
        let verified = crate::fs_auth::authorize_path(
            &state.0,
            &auth,
            trimmed,
            &allowed,
            tok,
            crate::fs_auth::SelectionKind::Image,
        )?;
        verified_paths.push(verified.display().to_string());
    }
    input.reference_paths = verified_paths;
    state
        .0
        .generate_asset_variants(input)
        .await
        .map_err(ipc_error)
}
#[tauri::command]
pub fn save_artifact_as(
    state: State<'_, AppState>,
    auth: State<'_, crate::fs_auth::AuthorizedPaths>,
    artifact_path: String,
    destination_path: String,
    selection_token: Option<String>,
) -> Result<String, String> {
    let allowed = [state.0.exports_dir(), state.0.artifacts_dir()];
    let verified_dest = crate::fs_auth::authorize_path(
        &state.0,
        &auth,
        &destination_path,
        &allowed,
        selection_token.as_deref(),
        crate::fs_auth::SelectionKind::Save,
    )?;
    state
        .0
        .save_artifact_as(artifact_path, verified_dest.display().to_string())
        .map_err(ipc_error)
}
