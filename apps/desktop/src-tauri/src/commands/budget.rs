use super::*;
#[tauri::command]
pub fn get_budget_status(state: State<'_, AppState>) -> Result<Vec<BudgetStatus>, String> {
    state.0.get_budget_status().map_err(ipc_error)
}
