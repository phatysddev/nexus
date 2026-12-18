use super::*;
#[tauri::command]
pub fn list_approvals(
    state: State<'_, AppState>,
    status: Option<String>,
) -> Result<Vec<ApprovalRecord>, String> {
    state.0.list_approvals(status).map_err(ipc_error)
}
#[tauri::command]
pub fn get_pending_approval_count(state: State<'_, AppState>) -> Result<usize, String> {
    state.0.get_pending_approval_count().map_err(ipc_error)
}
#[tauri::command]
pub async fn resolve_approval(
    state: State<'_, AppState>,
    id: i64,
    decision: String,
) -> Result<ApprovalResolutionResult, String> {
    state
        .0
        .resolve_approval(id, decision)
        .await
        .map_err(ipc_error)
}
