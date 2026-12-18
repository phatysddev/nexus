use super::*;
use nexus_core::config::MemoryConfig;
use nexus_core::domain::brain::{BrainIndexStatus, BrainIndexSyncReport, BrainSearchHit};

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

#[tauri::command]
pub async fn search_brain(
    state: State<'_, AppState>,
    input: SearchBrainInput,
) -> Result<Vec<BrainSearchHit>, String> {
    state.0.search_brain(input).await.map_err(ipc_error)
}

#[tauri::command]
pub fn get_brain_index_status(state: State<'_, AppState>) -> Result<BrainIndexStatus, String> {
    state.0.get_brain_index_status().map_err(ipc_error)
}

#[tauri::command]
pub async fn reindex_brain(state: State<'_, AppState>) -> Result<BrainIndexSyncReport, String> {
    state.0.reindex_brain().await.map_err(ipc_error)
}

#[tauri::command]
pub fn update_memory_search_settings(
    state: State<'_, AppState>,
    input: UpdateMemorySearchSettingsInput,
) -> Result<MemoryConfig, String> {
    state
        .0
        .update_memory_search_settings(input)
        .map_err(ipc_error)
}
