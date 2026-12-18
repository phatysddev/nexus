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
    input: GenerateVariantsInput,
) -> Result<GenerateVariantsOutput, String> {
    state
        .0
        .generate_asset_variants(input)
        .await
        .map_err(ipc_error)
}
#[tauri::command]
pub fn save_artifact_as(
    state: State<'_, AppState>,
    artifact_path: String,
    destination_path: String,
) -> Result<String, String> {
    state
        .0
        .save_artifact_as(artifact_path, destination_path)
        .map_err(ipc_error)
}
