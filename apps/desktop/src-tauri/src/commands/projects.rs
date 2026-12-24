use super::*;
use nexus_core::domain::project::{Project, ProjectPermissionMode, SaveProjectInput};

#[tauri::command]
pub fn list_projects(state: State<'_, AppState>) -> Result<Vec<Project>, String> {
    state.0.list_projects().map_err(ipc_error)
}

#[tauri::command]
pub fn save_project(
    state: State<'_, AppState>,
    input: SaveProjectInput,
) -> Result<Project, String> {
    state.0.save_project(input).map_err(ipc_error)
}

#[tauri::command]
pub fn delete_project(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.0.delete_project(id).map_err(ipc_error)
}

#[tauri::command]
pub fn update_project_permission(
    state: State<'_, AppState>,
    project_id: String,
    permission_mode: ProjectPermissionMode,
) -> Result<Project, String> {
    state
        .0
        .update_project_permission(project_id, permission_mode)
        .map_err(ipc_error)
}
