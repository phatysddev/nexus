use super::*;
use nexus_core::domain::task::{
    CreateTaskInput, GoalDispatchResult, PlanAndDispatchInput, SaveSprintInput, SprintRecord,
    TaskRecord, TaskRunRecord, UpdateTaskInput,
};

#[tauri::command]
pub fn list_tasks(state: State<'_, AppState>) -> Result<Vec<TaskRecord>, String> {
    state.0.list_tasks().map_err(ipc_error)
}

#[tauri::command]
pub fn create_task(
    state: State<'_, AppState>,
    input: CreateTaskInput,
) -> Result<TaskRecord, String> {
    state.0.create_task(input).map_err(ipc_error)
}

#[tauri::command]
pub fn update_task(
    state: State<'_, AppState>,
    id: String,
    input: UpdateTaskInput,
) -> Result<TaskRecord, String> {
    state.0.update_task(id, input).map_err(ipc_error)
}

#[tauri::command]
pub fn move_task_status(
    state: State<'_, AppState>,
    id: String,
    status: String,
    position: Option<i64>,
) -> Result<TaskRecord, String> {
    state
        .0
        .move_task_status(id, status, position)
        .map_err(ipc_error)
}

#[tauri::command]
pub fn accept_task(state: State<'_, AppState>, id: String) -> Result<TaskRecord, String> {
    state.0.accept_task(id).map_err(ipc_error)
}

#[tauri::command]
pub fn list_sprints(
    state: State<'_, AppState>,
    project_id: Option<String>,
) -> Result<Vec<SprintRecord>, String> {
    state.0.list_sprints(project_id).map_err(ipc_error)
}

#[tauri::command]
pub fn save_sprint(
    state: State<'_, AppState>,
    input: SaveSprintInput,
) -> Result<SprintRecord, String> {
    state.0.save_sprint(input).map_err(ipc_error)
}

#[tauri::command]
pub async fn plan_and_dispatch_goal(
    state: State<'_, AppState>,
    input: PlanAndDispatchInput,
) -> Result<GoalDispatchResult, String> {
    state
        .0
        .plan_and_dispatch_goal(input)
        .await
        .map_err(ipc_error)
}

#[tauri::command]
pub fn delete_task(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.0.delete_task(id).map_err(ipc_error)
}

#[tauri::command]
pub fn cancel_task_run(state: State<'_, AppState>, task_id: String) -> Result<TaskRecord, String> {
    state.0.cancel_task_run(task_id).map_err(ipc_error)
}

#[tauri::command]
pub fn get_task_logs(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<Vec<TaskRunRecord>, String> {
    state.0.get_task_logs(task_id).map_err(ipc_error)
}
