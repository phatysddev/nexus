use super::*;
#[tauri::command]
pub async fn get_overview_summary(state: State<'_, AppState>) -> Result<OverviewSummary, String> {
    state.0.get_overview_summary().await.map_err(ipc_error)
}
#[tauri::command]
pub async fn run_scheduled_job_now(
    state: State<'_, AppState>,
    job_id: String,
) -> Result<JobRunRecord, String> {
    state
        .0
        .run_scheduled_job_now(job_id)
        .await
        .map_err(ipc_error)
}
