use super::*;
use nexus_core::domain::task::{
    CreateTaskInput, GoalDispatchResult, PlanAndDispatchInput, TaskRecord, TaskRunRecord,
};

#[tauri::command]
pub fn list_tasks(state: State<'_, AppState>) -> Result<Vec<TaskRecord>, String> {
    state.0.list_tasks().map_err(ipc_error)
}

#[tauri::command]
pub fn create_task(state: State<'_, AppState>, input: CreateTaskInput) -> Result<TaskRecord, String> {
    state.0.create_task(input).map_err(ipc_error)
}

#[tauri::command]
pub async fn plan_and_dispatch_goal(
    state: State<'_, AppState>,
    input: PlanAndDispatchInput,
) -> Result<GoalDispatchResult, String> {
    state.0.plan_and_dispatch_goal(input).await.map_err(ipc_error)
}

#[tauri::command]
pub fn cancel_task_run(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<TaskRecord, String> {
    state.0.cancel_task_run(task_id).map_err(ipc_error)
}

#[tauri::command]
pub fn get_task_logs(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<Vec<TaskRunRecord>, String> {
    state.0.get_task_logs(task_id).map_err(ipc_error)
}
