use super::*;
use tauri_plugin_opener::OpenerExt;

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

#[tauri::command]
pub async fn start_google_oauth(
    app: AppHandle,
    state: State<'_, AppState>,
    input: Option<StartGoogleOAuthInput>,
) -> Result<StartGoogleOAuthResponse, String> {
    let flow = state
        .0
        .prepare_google_oauth(input.unwrap_or_default())
        .await
        .map_err(ipc_error)?;
    let response = flow.start_response();
    app.opener()
        .open_url(&response.authorization_url, None::<&str>)
        .map_err(err_str)?;

    let runtime = state.0.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(err) = runtime.complete_google_oauth(flow).await {
            tracing::warn!(error = %err, "Google OAuth loopback flow ended with error");
        }
    });

    Ok(response)
}

#[tauri::command]
pub fn get_google_auth_status(state: State<'_, AppState>) -> Result<GoogleAuthStatus, String> {
    state.0.get_google_auth_status().map_err(ipc_error)
}

#[tauri::command]
pub async fn disconnect_google_oauth(
    state: State<'_, AppState>,
) -> Result<GoogleAuthStatus, String> {
    state.0.disconnect_google_oauth().await.map_err(ipc_error)
}

#[tauri::command]
pub fn set_plugin_mode(
    state: State<'_, AppState>,
    server_id: String,
    mode: McpServerMode,
) -> Result<McpServerSummary, String> {
    state
        .0
        .set_plugin_mode(server_id, mode)
        .map_err(ipc_error)
}
