use super::*;
#[tauri::command]
pub fn list_agents(state: State<'_, AppState>) -> Result<Vec<AgentSummary>, String> {
    state.0.list_agents().map_err(ipc_error)
}
#[tauri::command]
pub fn save_agent(
    state: State<'_, AppState>,
    input: SaveAgentInput,
) -> Result<AgentSummary, String> {
    state.0.save_agent(input).map_err(ipc_error)
}
