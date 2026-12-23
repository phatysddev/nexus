use super::*;
#[tauri::command]
pub fn list_approvals(
    state: State<'_, AppState>,
    status: Option<String>,
    origin: Option<String>,
) -> Result<Vec<ApprovalRecord>, String> {
    let origin = match origin {
        Some(raw) => nexus_core::domain::approval::ApprovalOrigin::parse_filter(&raw)?,
        None => None,
    };
    state.0.list_approvals_filtered(status, origin).map_err(ipc_error)
}
#[tauri::command]
pub fn get_pending_autonomous_count(state: State<'_, AppState>) -> Result<usize, String> {
    state.0.get_pending_autonomous_count().map_err(ipc_error)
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
    scoped_config: Option<nexus_core::domain::approval::ScopedApprovalConfigInput>,
) -> Result<ApprovalResolutionResult, String> {
    state
        .0
        .resolve_approval_with_options(id, decision, strategy, scoped_config)
        .await
        .map_err(ipc_error)
}
#[tauri::command]
pub fn get_approval_deliveries(
    state: State<'_, AppState>,
    ids: Vec<i64>,
) -> Result<Vec<nexus_core::domain::approval::ApprovalDelivery>, String> {
    state.0.get_approval_deliveries(&ids).map_err(ipc_error)
}
#[tauri::command]
pub fn list_scoped_approvals(
    state: State<'_, AppState>,
    include_inactive: Option<bool>,
) -> Result<Vec<nexus_core::domain::approval::ScopedApprovalRule>, String> {
    state
        .0
        .list_scoped_approvals(include_inactive.unwrap_or(false))
        .map_err(ipc_error)
}
#[tauri::command]
pub fn revoke_scoped_approval(
    state: State<'_, AppState>,
    id: String,
) -> Result<nexus_core::domain::approval::ScopedApprovalRule, String> {
    state.0.revoke_scoped_approval(id).map_err(ipc_error)
}
#[tauri::command]
pub fn revoke_all_scoped_approvals(state: State<'_, AppState>) -> Result<usize, String> {
    state.0.revoke_all_scoped_approvals().map_err(ipc_error)
}
#[tauri::command]
pub fn query_audit_log(
    state: State<'_, AppState>,
    query: nexus_core::domain::approval::AuditLogQuery,
) -> Result<nexus_core::domain::approval::AuditLogPage, String> {
    state.0.query_audit_log(query).map_err(ipc_error)
}
#[tauri::command]
pub fn export_audit_log(
    state: State<'_, AppState>,
    query: nexus_core::domain::approval::AuditLogQuery,
    format: String,
) -> Result<String, String> {
    state.0.export_audit_log(query, format).map_err(ipc_error)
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
