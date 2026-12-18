use super::*;
#[tauri::command]
pub async fn chat(state: State<'_, AppState>, input: ChatInput) -> Result<ChatOutput, String> {
    state.0.chat(input).await.map_err(ipc_error)
}
#[tauri::command]
pub async fn run_generative_agent(
    state: State<'_, AppState>,
    input: RunGenerativeAgentInput,
) -> Result<AgentRunOutput, String> {
    state.0.run_generative_agent(input).await.map_err(ipc_error)
}
#[tauri::command]
pub async fn run_agent(
    state: State<'_, AppState>,
    input: RunAgentInput,
) -> Result<AgentRunOutput, String> {
    state.0.run_agent(input).await.map_err(ipc_error)
}
