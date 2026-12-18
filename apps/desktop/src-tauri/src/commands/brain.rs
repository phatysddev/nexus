use super::*;
#[tauri::command]
pub fn save_memory(
    state: State<'_, AppState>,
    input: SaveMemoryInput,
) -> Result<MemoryEntry, String> {
    state.0.save_memory(input).map_err(ipc_error)
}
#[tauri::command]
pub fn delete_memory(state: State<'_, AppState>, path: String) -> Result<(), String> {
    state.0.delete_memory(path).map_err(ipc_error)
}
#[tauri::command]
pub fn list_memories(
    state: State<'_, AppState>,
    scope: Option<String>,
) -> Result<Vec<MemoryEntry>, String> {
    state.0.list_memories(scope).map_err(ipc_error)
}
