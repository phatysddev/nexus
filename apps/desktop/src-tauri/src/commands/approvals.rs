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
    strategy: Option<nexus_core::orchestrator::worktree::Strategy>,
) -> Result<ApprovalResolutionResult, String> {
    state
        .0
        .resolve_approval_with_strategy(id, decision, strategy)
        .await
        .map_err(ipc_error)
}
#[tauri::command]
pub fn list_worktrees(
    state: State<'_, AppState>,
) -> Result<Vec<nexus_core::storage::worktree_repo::WorktreeRecord>, String> {
    state.0.list_worktrees().map_err(ipc_error)
}
#[tauri::command]
pub async fn get_worktree_diff(
    state: State<'_, AppState>,
    run_id: String,
) -> Result<nexus_core::orchestrator::worktree::Diff, String> {
    state.0.get_worktree_diff(&run_id).await.map_err(ipc_error)
}
#[tauri::command]
pub async fn cleanup_worktree(state: State<'_, AppState>, run_id: String) -> Result<(), String> {
    state.0.cleanup_worktree(&run_id).await.map_err(ipc_error)
}
