use super::*;
use nexus_core::domain::chat::{ActiveSessionResolution, ChatThreadDetail, ChatThreadSummary};
use nexus_core::services::{GenerateVariantsInput, GenerateVariantsOutput};

#[tauri::command]
pub fn resolve_active_chat_session(
    state: State<'_, AppState>,
    project_id: Option<String>,
) -> Result<ActiveSessionResolution, String> {
    state
        .0
        .resolve_active_chat_session(project_id)
        .map_err(ipc_error)
}

#[tauri::command]
pub fn list_chat_threads(
    state: State<'_, AppState>,
    query: Option<String>,
    limit: Option<usize>,
    project_id: Option<String>,
) -> Result<Vec<ChatThreadSummary>, String> {
    state
        .0
        .list_chat_threads(query, limit, project_id)
        .map_err(ipc_error)
}

#[tauri::command]
pub fn create_chat_thread(
    state: State<'_, AppState>,
    project_id: Option<String>,
    title: Option<String>,
) -> Result<ChatThreadSummary, String> {
    state
        .0
        .create_chat_thread(project_id, title)
        .map_err(ipc_error)
}

#[tauri::command]
pub fn get_chat_thread(
    state: State<'_, AppState>,
    thread_id: String,
) -> Result<Option<ChatThreadDetail>, String> {
    state.0.get_chat_thread(thread_id).map_err(ipc_error)
}

#[tauri::command]
pub fn save_chat_thread_draft(
    state: State<'_, AppState>,
    thread_id: String,
    draft_text: Option<String>,
) -> Result<(), String> {
    state
        .0
        .save_chat_thread_draft(thread_id, draft_text)
        .map_err(ipc_error)
}

#[tauri::command]
pub fn delete_chat_thread(state: State<'_, AppState>, thread_id: String) -> Result<bool, String> {
    state.0.delete_chat_thread(thread_id).map_err(ipc_error)
}

// The core validates artifact IDs and applies the reference transfer policy.
#[tauri::command]
pub async fn chat(
    state: State<'_, AppState>,
    input: ChatInput,
    request_id: Option<String>,
) -> Result<ChatOutput, String> {
    state
        .0
        .chat_request(input, request_id)
        .await
        .map_err(ipc_error)
}

#[tauri::command]
pub async fn resume_chat_message(
    state: State<'_, AppState>,
    input: ChatInput,
    request_id: String,
) -> Result<ChatOutput, String> {
    state
        .0
        .resume_chat_message(input, Some(request_id))
        .await
        .map_err(ipc_error)
}
#[tauri::command]
pub async fn run_generative_agent(
    state: State<'_, AppState>,
    input: RunGenerativeAgentInput,
) -> Result<AgentRunOutput, String> {
    state.0.run_generative_agent(input).await.map_err(ipc_error)
}
#[tauri::command]
pub async fn generate_asset_variants(
    state: State<'_, AppState>,
    auth: State<'_, crate::fs_auth::AuthorizedPaths>,
    mut input: GenerateVariantsInput,
    request_id: Option<String>,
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
        .chat_variants(input, request_id)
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

#[tauri::command]
pub fn stop_chat(state: State<'_, AppState>, request_id: String, thread_id: String) {
    state.0.stop_chat(request_id, thread_id);
}
