use super::*;
use nexus_core::config::CatalogModel;
use nexus_core::router::OllamaModelsResult;

#[tauri::command]
pub fn get_providers_status(state: State<'_, AppState>) -> Result<ProvidersStatus, String> {
    state.0.get_providers_status().map_err(ipc_error)
}
#[tauri::command]
pub async fn test_provider_connection(
    state: State<'_, AppState>,
    provider: String,
    base_url: Option<String>,
    api_key_override: Option<String>,
) -> Result<ProviderTestResult, String> {
    state
        .0
        .test_provider_connection_with_overrides(provider, base_url, api_key_override)
        .await
        .map_err(ipc_error)
}
#[tauri::command]
pub async fn ping_provider_model(
    state: State<'_, AppState>,
    input: PingProviderModelInput,
) -> Result<ModelPingResult, String> {
    state.0.ping_provider_model(input).await.map_err(ipc_error)
}
#[tauri::command]
pub async fn list_ollama_models(state: State<'_, AppState>) -> Result<OllamaModelsResult, String> {
    state.0.list_ollama_models().await.map_err(ipc_error)
}
#[tauri::command]
pub async fn list_provider_models(
    state: State<'_, AppState>,
    provider: String,
    refresh: bool,
) -> Result<Vec<CatalogModel>, String> {
    state
        .0
        .list_provider_models(provider, refresh)
        .await
        .map_err(ipc_error)
}
#[tauri::command]
pub fn clear_provider_api_key(
    state: State<'_, AppState>,
    provider: String,
) -> Result<ProvidersStatus, String> {
    state.0.clear_provider_api_key(provider).map_err(ipc_error)
}
#[tauri::command]
pub fn update_privacy_routing_flags(
    state: State<'_, AppState>,
    input: UpdatePrivacyRoutingInput,
) -> Result<ProvidersStatus, String> {
    state
        .0
        .update_privacy_routing_flags(input)
        .map_err(ipc_error)
}
#[tauri::command]
pub fn configure_provider(
    state: State<'_, AppState>,
    input: ConfigureProviderInput,
) -> Result<ProvidersStatus, String> {
    state.0.configure_provider(input).map_err(ipc_error)
}
#[tauri::command]
pub fn update_budget_guard_config(
    state: State<'_, AppState>,
    input: UpdateBudgetGuardInput,
) -> Result<ProvidersStatus, String> {
    state.0.update_budget_guard_config(input).map_err(ipc_error)
}
#[tauri::command]
pub fn get_notifications_config(state: State<'_, AppState>) -> Result<NotificationsConfig, String> {
    state.0.get_notifications_config().map_err(ipc_error)
}
#[tauri::command]
pub fn update_notifications_config(
    state: State<'_, AppState>,
    input: NotificationsConfig,
) -> Result<NotificationsConfig, String> {
    state
        .0
        .update_notifications_config(input)
        .map_err(ipc_error)
}
#[tauri::command]
pub fn send_test_notification(
    state: State<'_, AppState>,
) -> Result<NotificationTestResult, String> {
    state.0.send_test_notification().map_err(ipc_error)
}

#[tauri::command]
pub fn get_privacy_settings(state: State<'_, AppState>) -> Result<PrivacySettings, String> {
    state.0.get_privacy_settings().map_err(ipc_error)
}

#[tauri::command]
pub fn update_privacy_settings(
    state: State<'_, AppState>,
    input: PrivacySettings,
) -> Result<PrivacySettings, String> {
    state.0.update_privacy_settings(input).map_err(ipc_error)
}

#[tauri::command]
pub fn get_builtin_tools_settings(
    state: State<'_, AppState>,
) -> Result<BuiltinToolsSettings, String> {
    state.0.get_builtin_tools_settings().map_err(ipc_error)
}

#[tauri::command]
pub fn update_builtin_tools_settings(
    state: State<'_, AppState>,
    input: UpdateBuiltinToolsSettingsInput,
) -> Result<BuiltinToolsSettings, String> {
    state
        .0
        .update_builtin_tools_settings(input)
        .map_err(ipc_error)
}
