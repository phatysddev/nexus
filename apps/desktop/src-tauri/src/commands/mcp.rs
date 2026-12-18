use super::*;
#[tauri::command]
pub async fn test_native_agent(
    input: NativeSyntheticTestRequest,
) -> Result<NativeSyntheticTestResult, String> {
    Ok(run_native_synthetic_test(input).await)
}
#[tauri::command]
pub fn list_mcp_servers(state: State<'_, AppState>) -> Result<Vec<McpServerSummary>, String> {
    state.0.list_mcp_servers().map_err(ipc_error)
}
#[tauri::command]
pub async fn test_mcp_connection(
    state: State<'_, AppState>,
    server_id: String,
) -> Result<McpConnectionTestResult, String> {
    state
        .0
        .test_mcp_connection(server_id)
        .await
        .map_err(ipc_error)
}
#[tauri::command]
pub async fn list_mcp_tools(
    state: State<'_, AppState>,
    server_id: String,
) -> Result<Vec<McpTool>, String> {
    state.0.list_mcp_tools(server_id).await.map_err(ipc_error)
}
#[tauri::command]
pub fn update_mcp_server_config(
    state: State<'_, AppState>,
    input: UpdateMcpServerInput,
) -> Result<McpServerSummary, String> {
    state.0.update_mcp_server_config(input).map_err(ipc_error)
}
